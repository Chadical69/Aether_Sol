use aether::{audio, database, decoder::{command, Decoder}, dsp::{Effects, EqFilter, FilterKind, Processor}, library, lyrics, playlist};
use std::{io::Read, path::Path};

#[test]
fn session_checkpoints_restore_legacy_queues_and_reset_on_edit() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("library.db");
    let mut db = database::open(&path).unwrap();
    let legacy = serde_json::json!({"items":[5,5,1],"index":0,"position":0});
    database::put_setting(&db,"session",&legacy).unwrap();
    assert_eq!(database::session(&db).unwrap(),legacy);
    database::save_session(&mut db,&serde_json::json!({"index":1,"position":7,"repeat":"one"})).unwrap();
    drop(db);
    let mut db = database::open(&path).unwrap();
    assert_eq!(database::session(&db).unwrap(),serde_json::json!({"items":[5,5,1],"index":1,"position":7,"repeat":"one"}));
    let empty = serde_json::json!({"items":[],"index":-1,"position":0});
    database::save_session(&mut db,&empty).unwrap();
    assert_eq!(database::session(&db).unwrap(),empty);
}

#[test]
fn playlist_edits_preserve_duplicates_and_gaps() {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE playlists(id INTEGER PRIMARY KEY,rule TEXT);
        INSERT INTO playlists VALUES(1,NULL);
        CREATE TABLE playlist_tracks(playlist INTEGER,position INTEGER,track INTEGER,PRIMARY KEY(playlist,position));
        INSERT INTO playlist_tracks VALUES(1,0,1),(1,2,2),(1,5,1),(1,7,4);").unwrap();
    playlist::move_or_remove(&mut db,1,1,Some(3)).unwrap();
    assert_eq!(playlist::ids(&db,1).unwrap(),[1,1,4,2]);
    playlist::move_or_remove(&mut db,1,2,Some(0)).unwrap();
    playlist::move_or_remove(&mut db,1,1,None).unwrap();
    assert!(playlist::move_or_remove(&mut db,1,0,Some(3)).is_err());
    assert_eq!(playlist::ids(&db,1).unwrap(),[4,1,2]);
}

#[test]
fn android_playlist_matches_unique_paths_in_order() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE tracks (id INTEGER, path TEXT);
        INSERT INTO tracks VALUES (1,'/imports/a/Album/song.flac'),
        (2,'/imports/b/Other/song.flac'),(3,'/imports/b/unique.mp3');").unwrap();
    let list = "#EXTM3U\nsong.flac\nOther/song.flac\nunique.mp3\nAlbum/song.flac\nunique.mp3";
    assert_eq!(playlist::indexed_paths(&db,list).unwrap(),vec![2,3,1,3]);
}

fn tools() -> Decoder {
    let dir = std::env::var_os("AETHER_CODEC_DIR").expect("GitHub Actions stages the codec tools before testing");
    let decoder = Decoder::at(Path::new(&dir));
    decoder.check().expect("Bundled FFmpeg and FFprobe must launch");
    decoder
}

fn encode(decoder: &Decoder, dest: &Path, encoder: &str) {
    // The bundled FFmpeg omits libavdevice, which provides the lavfi input.
    // Generate the same tone as stereo PCM so the tests use only file demuxers.
    const SAMPLE_RATE: u32 = 48_000;
    const FRAMES: u32 = SAMPLE_RATE * 55 / 100;
    let source_dir = tempfile::tempdir().expect("Create a PCM fixture directory");
    let source = source_dir.path().join("tone.pcm");
    let mut pcm = Vec::with_capacity(FRAMES as usize * 4);
    for frame in 0..FRAMES {
        let phase = std::f64::consts::TAU * 523.0 * f64::from(frame) / f64::from(SAMPLE_RATE);
        let sample = ((i16::MAX as f64 / 8.0 * phase.sin()).round() as i16).to_le_bytes();
        pcm.extend_from_slice(&sample);
        pcm.extend_from_slice(&sample);
    }
    std::fs::write(&source, pcm).expect("Write stereo PCM fixture");

    let result = command(&decoder.ffmpeg)
        .args(["-nostdin","-v","error","-y","-f","s16le","-ar",&SAMPLE_RATE.to_string(),"-ac","2","-i"])
        .arg(&source)
        .args(["-metadata","title=Aether Fixture","-metadata","artist=Test Artist","-metadata","album=Library Test",
            "-metadata","genre=Test","-metadata","lyrics=Embedded lyrics","-c:a",encoder,"-strict","-2"])
        .arg(dest).output().expect("FFmpeg can generate an audio fixture");
    assert!(result.status.success(), "{encoder}: {}",String::from_utf8_lossy(&result.stderr));
}

#[test]
fn detect_and_decode_bundled_audio() {
    let decoder = tools();
    let temp = tempfile::tempdir().unwrap();
    let cases = [
        ("wav","pcm_s24le","pcm_s24le"),("flac","flac","flac"),("aac","aac","aac"),("aac.m4a","aac","aac"),("m4a","alac","alac"),
        ("ogg","vorbis","vorbis"),("opus","opus","opus"),("wma","wmav2","wmav2"),("aiff","pcm_s24be","pcm_s24be"),
        ("wv","wavpack","wavpack"),("tta","tta","tta"),("mp2","mp2","mp2"),("ac3","ac3","ac3"),
        ("dts","dca","dts"),
    ];
    for (ext,enc,codec) in cases {
        let dest = temp.path().join(format!("fixture.{ext}"));
        encode(&decoder,&dest,enc);
        validate_decode(&decoder,&dest,codec);
    }
    // MPEG-1 Layer III frames with zero spectral data and a 128 kbps CBR header.
    let mut frame = vec![0; 417];
    frame[..4].copy_from_slice(&[0xff,0xfb,0x90,0x00]);
    let mp3 = temp.path().join("silence.mp3");
    std::fs::write(&mp3,frame.repeat(20)).unwrap();
    validate_decode(&decoder,&mp3,"mp3");

    let mislabeled = temp.path().join("wav-with-flac-extension.flac");
    std::fs::copy(temp.path().join("fixture.wav"),&mislabeled).unwrap();
    validate_decode(&decoder,&mislabeled,"pcm_s24le");

    let damaged = temp.path().join("damaged.flac");
    std::fs::write(&damaged,b"this is not a valid audio file").unwrap();
    let error = decoder.probe(&damaged).expect_err("A recognized extension alone does not make a file playable");
    assert!(error.starts_with("Unsupported or damaged file"), "{error}");
}

#[test]
fn decode_dsf_and_dsdiff_to_pcm() {
    let decoder = tools();
    let temp = tempfile::tempdir().unwrap();
    let samples = vec![0x69; 4096 * 2 * 40];
    let mut dsf = b"DSD ".to_vec();
    dsf.extend(28_u64.to_le_bytes());
    dsf.extend((92 + samples.len() as u64).to_le_bytes());
    dsf.extend(0_u64.to_le_bytes());
    dsf.extend(b"fmt ");
    dsf.extend(52_u64.to_le_bytes());
    for field in [1_u32, 0, 2, 2, 2_822_400, 1] { dsf.extend(field.to_le_bytes()); }
    dsf.extend((samples.len() as u64 * 4).to_le_bytes());
    dsf.extend(4096_u32.to_le_bytes());
    dsf.extend(0_u32.to_le_bytes());
    dsf.extend(b"data");
    dsf.extend((12 + samples.len() as u64).to_le_bytes());
    dsf.extend(&samples);
    let path = temp.path().join("fixture.dsf");
    std::fs::write(&path, dsf).unwrap();
    validate_decode(&decoder,&path,"dsd_lsbf_planar");

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = id.to_vec();
        chunk.extend((data.len() as u64).to_be_bytes());
        chunk.extend(data);
        if data.len() % 2 != 0 { chunk.push(0); }
        chunk
    }
    let mut properties = b"SND ".to_vec();
    properties.extend(chunk(b"FS  ", &2_822_400_u32.to_be_bytes()));
    properties.extend(chunk(b"CHNL", b"\x00\x02SLFTSRGT"));
    properties.extend(chunk(b"CMPR", b"DSD \x03DSD"));
    let mut form = b"DSD ".to_vec();
    form.extend(chunk(b"FVER", &0x0105_0000_u32.to_be_bytes()));
    form.extend(chunk(b"PROP", &properties));
    form.extend(chunk(b"DSD ", &samples));
    let path = temp.path().join("fixture.dff");
    std::fs::write(&path,chunk(b"FRM8",&form)).unwrap();
    validate_decode(&decoder,&path,"dsd_msbf");
}

fn validate_decode(decoder: &Decoder, dest: &Path, codec: &str) {
    let item = decoder.probe(dest).unwrap_or_else(|error| panic!("{codec}: {error}"));
    assert_eq!(item.codec,codec);
    assert!(item.sample_rate >= 44100);
    let mut process = decoder.pcm(&item,0.0,48000,1.0).unwrap();
    let mut pcm = Vec::new();
    process.stdout.take().unwrap().read_to_end(&mut pcm).unwrap();
    assert!(process.wait().unwrap().success(), "{codec}: decoder exited with an error");
    assert!(pcm.len() > 10000 && pcm.len() % 8 == 0, "{codec}: decoded stereo samples missing");
}

#[test]
fn album_groups_separate_artists_and_artwork_overrides_persist() {
    let decoder = tools();
    let temp = tempfile::tempdir().unwrap();
    let fixture = temp.path().join("record.flac");
    encode(&decoder,&fixture,"flac");
    let mut item = decoder.probe(&fixture).unwrap();
    let path = temp.path().join("library.db");
    let conn = database::open(&path).unwrap();
    database::store(&conn,&item,"","0",100).unwrap();
    item.path = temp.path().join("other.flac").to_string_lossy().into_owned();
    item.album_artist = "Different Album Artist".into();
    database::store(&conn,&item,"","0",120).unwrap();

    let groups = database::groups(&conn,"recent_albums",4,0).unwrap();
    assert_eq!(groups.len(),2);
    let newest = &groups[0];
    assert_eq!(newest.subtitle,"Different Album Artist");
    let found = database::query(&conn,"albums",&newest.key,"","album",0).unwrap();
    assert_eq!(found.total,1);
    assert_eq!(found.tracks[0].path,item.path);

    let artwork = decoder.decode_cover(Path::new("ui/assets/hero.jpg")).unwrap();
    assert!(artwork.starts_with(b"\xff\xd8\xff"));
    database::set_artwork_override(&conn,newest.id,Some(&artwork)).unwrap();
    drop(conn);
    let conn = database::open(&path).unwrap();
    assert_eq!(database::artwork_override(&conn,newest.id).unwrap(), Some(artwork));
    database::set_artwork_override(&conn,newest.id,None).unwrap();
    assert_eq!(database::artwork_override(&conn,newest.id).unwrap(),None);
}

#[test]
fn stereo_ambience_keeps_the_mono_mix() {
    let settings = Effects { surround:1.0,..Effects::default() };
    let mut processor = Processor::new(settings,48000,0.0);
    assert_eq!(processor.frame([0.5,-0.5],0.0,0.0),[0.5,-0.5]);
    for _ in 1..624 {
        assert_eq!(processor.frame([0.0,0.0],0.0,0.0),[0.0,0.0]);
    }
    let frame = processor.frame([0.0,0.0],0.0,0.0);
    assert!(frame[0] > 0.1);
    assert_eq!(frame[0] + frame[1],0.0);
}

#[test]
fn parametric_preset_applies_shelves_and_peaks_at_their_frequencies() {
    fn gain(kind: FilterKind, frequency: f32, sample_frequency: f32) -> f64 {
        let filters = vec![EqFilter {kind,frequency,gain:6.0,q:0.707}];
        let rate = 48_000;
        let mut processor = Processor::new(Effects { filters,..Effects::default() },rate,0.0);
        let mut input = 0.0;
        let mut output = 0.0;
        for index in 0..rate {
            let angle = std::f64::consts::TAU * f64::from(sample_frequency) * f64::from(index) / f64::from(rate);
            let sample = (0.1 * angle.sin()) as f32;
            let processed = processor.frame([sample; 2],0.0,0.0)[0];
            if index >= rate / 2 {
                input += f64::from(sample).powi(2);
                output += f64::from(processed).powi(2);
            }
        }
        10.0 * (output / input).log10()
    }
    assert!(gain(FilterKind::LowShelf,1000.0,50.0) > 5.9);
    assert!(gain(FilterKind::HighShelf,1000.0,8000.0) > 5.9);
    assert!((gain(FilterKind::Peak,1000.0,1000.0) - 6.0).abs() < 0.05);
    assert!(gain(FilterKind::Peak,1000.0,50.0).abs() < 0.05);
}

#[test]
fn index_metadata_query_and_reconcile_folders() {
    let decoder = tools();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Music");
    let album = root.join("Album");
    std::fs::create_dir_all(&album).unwrap();
    let media = album.join("fixture.flac");
    encode(&decoder,&media,"flac");
    let mut conn = database::open(&temp.path().join("library.db")).unwrap();
    let folder = root.to_str().unwrap();
    conn.execute("INSERT INTO roots VALUES(?)",[folder]).unwrap();
    assert_eq!(library::scan(&mut conn,&decoder,folder).unwrap(),(1,0));
    let scan = database::query(&conn,"songs","","aether fixture","album",0).unwrap();
    let item = &scan.tracks[0];
    assert_eq!(scan.total,1);
    assert_eq!(item.artist,"Test Artist");
    assert_eq!(item.album,"Library Test");
    assert_eq!(item.genre,"Test");
    assert_eq!(item.sample_rate,48000);
    assert!(item.duration > 0.5);
    assert_eq!(lyrics::read(&conn,&decoder,item).unwrap(),"Embedded lyrics");
    std::fs::write(media.with_extension("lrc"),"[00:01.00]Sidecar").unwrap();
    assert_eq!(lyrics::read(&conn,&decoder,item).unwrap(),"[00:01.00]Sidecar");
    let original = std::fs::read(&media).unwrap();
    lyrics::save(&conn,item.id,"[00:02.00]Saved").unwrap();
    drop(conn);
    let mut conn = database::open(&temp.path().join("library.db")).unwrap();
    let restored = database::track(&conn,item.id).unwrap();
    assert_eq!(lyrics::read(&conn,&decoder,&restored).unwrap(),"[00:02.00]Saved");
    assert_eq!(std::fs::read(&media).unwrap(),original);
    assert_eq!(library::scan(&mut conn,&decoder,folder).unwrap(),(1,0));
    assert_eq!(database::query(&conn,"songs","","","title",0).unwrap().tracks[0].id,item.id);
    std::fs::rename(media,album.join("renamed.flac")).unwrap();
    assert_eq!(library::scan(&mut conn,&decoder,folder).unwrap(),(1,0));
    assert!(database::query(&conn,"songs","","renamed","title",0).unwrap().tracks[0].path.ends_with("renamed.flac"));
    std::fs::remove_file(album.join("renamed.flac")).unwrap();
    assert_eq!(library::scan(&mut conn,&decoder,folder).unwrap(),(0,0));
    assert_eq!(database::query(&conn,"songs","","aether","title",0).unwrap().total,0);
}

#[test]
fn playlists_settings_and_tag_edits_persist() {
    let decoder = tools();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("one.flac");
    encode(&decoder,&file,"flac");
    let db_path = temp.path().join("state.db");
    let mut conn = database::open(&db_path).unwrap();
    let first = library::import(&conn,&decoder,&file,"").unwrap();
    let other = temp.path().join("two.flac");
    std::fs::copy(&file,&other).unwrap();
    let second = library::import(&conn,&decoder,&other,"").unwrap();
    let batch = database::queue_tracks(&conn,&[first,second,first,-1]).unwrap();
    assert_eq!(batch.len(),2);
    assert!(database::queue_tracks(&conn,&[first;151]).is_err());
    conn.execute("INSERT INTO favorites SELECT id FROM tracks",[]).unwrap();
    conn.execute("INSERT INTO history SELECT id,1 FROM tracks",[]).unwrap();
    let artists = database::page(&conn,"favorites","","","recent",0,true).unwrap();
    assert_eq!(artists.tracks.len(),1);
    assert_eq!(artists.tracks[0].id,second);
    assert_eq!(database::query(&conn,"favorites","","","recent",0).unwrap().total,2);
    assert_eq!(database::ids(&conn,"history","","","recent").unwrap(),[first,second]);
    assert_eq!(database::query(&conn,"duplicates","","","title",0).unwrap().total,2);
    let list = playlist::create(&conn,"Desk mixes",None).unwrap();
    playlist::append(&conn,list,first).unwrap();
    playlist::replace(&mut conn,list,&[second,first,second]).unwrap();
    let smart = playlist::create(&conn,"Fixture search",Some("Artist")).unwrap();
    database::edit(&mut conn,first,database::Tags { title:"Edited title".into(),artist:"Test Artist".into(),album:"Library Test".into(),
        album_artist:"Various".into(),genre:"Test".into(),year:"2026".into(),track:2,disc:1 }).unwrap();
    database::put_setting(&conn,"preferences",&serde_json::json!({"theme":"amoled","volume":0.5})).unwrap();
    drop(conn);

    let conn = database::open(&db_path).unwrap();
    assert_eq!(database::track(&conn,first).unwrap().title,"Edited title");
    assert_eq!(database::query(&conn,"songs","","edited","title",0).unwrap().total,1);
    assert_eq!(database::setting(&conn,"preferences").unwrap()["theme"],"amoled");
    let order: Vec<_> = playlist::tracks(&conn,list,"",0).unwrap().tracks.into_iter().map(|t| t.id).collect();
    assert_eq!(order,[second,first,second]);
    assert_eq!(playlist::tracks(&conn,smart,"",0).unwrap().total,2);
    let out = temp.path().join("desk.m3u8");
    playlist::export(&conn,list,&out).unwrap();
    let exported = std::fs::read_to_string(out).unwrap();
    assert_eq!(playlist::paths(&exported,temp.path()).count(),3);
    assert_eq!(playlist::paths("\u{feff}#EXTM3U\nsub/song.flac\nhttps://example.invalid/a.mp3\n",temp.path()).next().unwrap(),temp.path().join("sub/song.flac"));
}

#[test]
fn mock_output_applies_gain_and_channel_layout() {
    let mut out = [9.0_f32; 4];
    audio::write_frame(&mut out,[0.5,-0.25],0.8);
    assert_eq!(out,[0.4,-0.2,0.0,0.0]);
    let mut mono = [0.0_f32; 1];
    audio::write_frame(&mut mono,[1.0,0.0],0.5);
    assert_eq!(mono,[0.25]);
    let fx = Effects { width:0.0, fade_in:2.0,..Effects::default() };
    let mut processor = Processor::new(fx,48000,0.0);
    let result = processor.frame([0.5,0.0],1.0,10.0);
    assert!((result[0]-0.125).abs()<0.0001 && result[0]==result[1]);
}

