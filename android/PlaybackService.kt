package audio.aether.player

import android.app.*
import android.content.*
import android.media.*
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.IBinder
import java.lang.ref.WeakReference

class PlaybackService : Service() {
    companion object {
        private var owner = WeakReference<MainActivity>(null)
        private var instance: PlaybackService? = null
        private var state = Options()
        fun update(activity: MainActivity, next: Options) {
            activity.runOnUiThread {
                owner = WeakReference(activity)
                if (next.title == null) {
                    next.title = state.title
                    next.artist = state.artist
                    next.duration = state.duration
                }
                state = next
                if (!next.running) activity.stopService(Intent(activity, PlaybackService::class.java))
                else if (instance != null) instance?.publish()
                else if (next.playing) activity.startForegroundService(Intent(activity, PlaybackService::class.java))
            }
        }
    }

    private lateinit var session: MediaSession
    private val audio by lazy { getSystemService(AudioManager::class.java) }
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
        .setOnAudioFocusChangeListener { if (it < 0) send("pause") }.build()
    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) { send("pause") }
    }

    private fun send(action: String, seconds: Double = 0.0) {
        owner.get()?.browser?.evaluateJavascript("window.aetherMedia?.('$action',$seconds)",null)
    }

    override fun onCreate() {
        super.onCreate()
        instance = this
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel("player","Playback",NotificationManager.IMPORTANCE_LOW))
        session = MediaSession(this,"Aether")
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = send("play")
            override fun onPause() = send("pause")
            override fun onSkipToNext() = send("next")
            override fun onSkipToPrevious() = send("previous")
            override fun onSeekTo(pos: Long) = send("position",pos / 1000.0)
            override fun onStop() = send("stop")
        })
        session.isActive = true
        registerReceiver(noisy,IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    private fun publish() {
        val s = state
        session.setMetadata(MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE,s.title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST,s.artist)
            .putLong(MediaMetadata.METADATA_KEY_DURATION,((s.duration ?: 0.0)*1000).toLong()).build())
        session.setPlaybackState(PlaybackState.Builder().setActions(
            PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or
            PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_STOP)
            .setState(if (s.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                (s.position*1000).toLong(),if (s.playing) 1f else 0f).build())
        val open = PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),PendingIntent.FLAG_IMMUTABLE)
        startForeground(1,Notification.Builder(this,"player")
            .setContentIntent(open).setContentTitle(s.title).setContentText(s.artist)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken)).build())
        if (!s.playing) audio.abandonAudioFocusRequest(focus)
        else if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) send("pause")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        publish()
        return START_NOT_STICKY
    }
    override fun onBind(intent: Intent): IBinder? = null
    override fun onDestroy() {
        instance = null
        unregisterReceiver(noisy)
        audio.abandonAudioFocusRequest(focus)
        session.release()
        super.onDestroy()
    }
}
