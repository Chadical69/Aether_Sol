package audio.aether.player

import android.os.Bundle
import android.system.Os
import android.view.WindowInsets
import android.view.WindowInsetsController
import androidx.activity.OnBackPressedCallback
import android.webkit.WebView

class MainActivity : TauriActivity() {
    var browser: WebView? = null
    var compact = false

    override fun onCreate(state: Bundle?) {
        Os.setenv("AETHER_NATIVE_DIR", applicationInfo.nativeLibraryDir, true)
        super.onCreate(state)
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsets.CONSUMED
        }
        window.decorView.requestApplyInsets()
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                val web = browser ?: return
                web.evaluateJavascript("window.aetherBack?.()") { if (it != "true") moveTaskToBack(true) }
            }
        })
    }

    override fun onDestroy() {
        if (isFinishing) stopService(android.content.Intent(this,PlaybackService::class.java))
        browser = null
        super.onDestroy()
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (compact && packageManager.hasSystemFeature("android.software.picture_in_picture")) {
            enterPictureInPictureMode(android.app.PictureInPictureParams.Builder()
                .setAspectRatio(android.util.Rational(16, 9)).build())
        }
    }

    fun immersive(enabled: Boolean) {
        window.insetsController?.apply {
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (enabled) hide(WindowInsets.Type.systemBars()) else show(WindowInsets.Type.systemBars())
        }
    }
}
