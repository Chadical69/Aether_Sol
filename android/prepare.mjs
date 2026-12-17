import { readFileSync, writeFileSync, mkdirSync, copyFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import assert from 'node:assert/strict';

const app = 'gen/android/app';
const main = app + '/src/main';
const read = path => readFileSync(path,'utf8');
const config = JSON.parse(read('tauri.conf.json'));
assert.equal(config.identifier,'audio.aether.player');
assert.equal(config.version, read('Cargo.toml').match(/^version = "([^"]+)"/m)[1]);
const activities = readdirSync(main,{recursive:true}).filter(f=>f.endsWith('MainActivity.kt'));
assert.equal(activities.length,1,'Run tauri android init first');
for (const file of readdirSync('android').filter(f=>f.endsWith('.kt'))) {
  copyFileSync('android/'+file,join(main,dirname(activities[0]),file));
}
const libs = app+'/codecs/arm64-v8a';
mkdirSync(libs,{recursive:true});
for (const name of ['ffmpeg','ffprobe']) {
  const data = readFileSync('vendor/runtime/'+name);
  assert.equal(data.readUInt32BE(),0x7f454c46);
  assert.equal(data.readUInt16LE(18),183,'Expected ARM64 codec');
  writeFileSync(libs+'/lib'+name+'.so',data);
}
mkdirSync(main+'/assets/notices',{recursive:true});
for (const file of readdirSync('vendor/runtime').filter(f=>f.startsWith('FFmpeg-'))) {
  copyFileSync('vendor/runtime/'+file,main+'/assets/notices/'+file);
}
const manifest = main+'/AndroidManifest.xml';
let xml = read(manifest);
if (!xml.includes('.PlaybackService')) {
  xml = xml.replace('<application',`<uses-permission android:name="android.permission.FOREGROUND_SERVICE"/>
    <uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK"/>
    <application`)
    .replace('<activity','<activity android:supportsPictureInPicture="true"')
    .replace('</application>','<service android:name=".PlaybackService" android:exported="false" android:stopWithTask="true" android:foregroundServiceType="mediaPlayback"/></application>')
    .replace(/ android:allowBackup="[^"]*"/g,'')
    .replace('<application','<application android:allowBackup="false"');
  assert.ok(xml.includes('.PlaybackService') && xml.includes('supportsPictureInPicture'));
  writeFileSync(manifest,xml);
}
const gradle = app+'/build.gradle.kts';
const build = read(gradle);
if (!build.includes('aetherUpload')) {
  writeFileSync(gradle,build.replace('isMinifyEnabled = true','isMinifyEnabled = false')+`
dependencies { implementation("androidx.documentfile:documentfile:1.0.1") }
android {
    sourceSets.getByName("main").jniLibs.srcDir("codecs")
    packaging.jniLibs.useLegacyPackaging = true
    packaging.jniLibs.keepDebugSymbols.add("**/libff*.so")
    if (System.getenv("AETHER_KEYSTORE") != null) {
        signingConfigs.create("aetherUpload") {
            storeFile = file(System.getenv("AETHER_KEYSTORE"))
            storePassword = System.getenv("AETHER_STORE_PASSWORD")
            keyAlias = System.getenv("AETHER_KEY_ALIAS")
            keyPassword = System.getenv("AETHER_KEY_PASSWORD")
        }
        buildTypes.getByName("release").signingConfig = signingConfigs.getByName("aetherUpload")
    }
}
`);
}
