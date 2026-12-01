use aether::{audio, database, decoder::{command, Decoder}, dsp::{Effects, Processor}, library, lyrics, playlist};
use std::{io::Read, path::Path};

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
        ("wav","pcm_s24le","pcm_s24le"),("flac","flac","flac"),("aac","aac","aac"),("m4a","alac","alac"),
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

