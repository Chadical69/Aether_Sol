package audio.aether.player

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.documentfile.provider.DocumentFile
import app.tauri.annotation.*
import app.tauri.plugin.*
import java.io.File
import java.util.UUID
import kotlin.concurrent.thread
import org.json.JSONArray

@InvokeArg
class Options {
    var roots = emptyArray<String>()
    var enabled = false
    var kind = ""
    var path = ""
    var name = ""
    var title: String? = null
    var artist: String? = null
    var playing = false
    var running = false
    var position = 0.0
    var duration: Double? = null
}

@TauriPlugin
class PlayerPlugin(private val host: Activity) : Plugin(host) {
    private val screen get() = host as MainActivity
    override fun load(webView: WebView) { screen.browser = webView }

    @Command fun fullscreen(invoke: Invoke) {
        val enabled = invoke.parseArgs(Options::class.java).enabled
        host.runOnUiThread {
            screen.immersive(enabled)
            invoke.resolve(JSObject())
        }
    }

    @Command fun compact(invoke: Invoke) {
        screen.compact = invoke.parseArgs(Options::class.java).enabled
        invoke.resolve(JSObject())
    }

    @Command fun playback(invoke: Invoke) {
        val state = invoke.parseArgs(Options::class.java)
        PlaybackService.update(screen, state)
        invoke.resolve(JSObject())
    }

    @Command fun pick(invoke: Invoke) {
        val kind = invoke.parseArgs(Options::class.java).kind
        val intent = if (kind == "folders") Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
        else Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = when (kind) {
                "audio" -> "audio/*"
                "artwork" -> "image/*"
                else -> "*/*"
            }
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, kind == "audio")
        }
        startActivityForResult(invoke, intent, "picked")
    }

    private val folders get() = host.getSharedPreferences("folders",0)

    @Command fun syncFolders(invoke: Invoke) {
        val roots = invoke.parseArgs(Options::class.java).roots
        thread {
            try {
                for (root in roots) {
                    val uri = Uri.parse(folders.getString(root,null) ?: continue)
                    val parent = File(host.filesDir,"imports/" + UUID.nameUUIDFromBytes(uri.toString().toByteArray()))
                    require(File(root).parentFile == parent)
                    val source = requireNotNull(DocumentFile.fromTreeUri(host,uri))
                    check(source.canRead() && source.name == File(root).name) { "Select the music folder again to restore access" }
                    copy(source,parent,0)
                }
                invoke.resolve(JSObject())
            } catch (e: Exception) { invoke.reject(e.message ?: "Could not refresh music") }
        }
    }

    private val formats = "mp3 wav flac aac m4a mp4 alac oga ogg opus wma aif aiff ape wv tta mp2 ac3 eac3 dts dsf dff mod xm it s3m caf mka au amr mpc jpg jpeg png lrc txt m3u m3u8".split(" ").toSet()

    private fun copy(doc: DocumentFile, parent: File, depth: Int): File {
        val name = requireNotNull(doc.name)
        require(depth < 64 && name.isNotBlank() && name != "." && name != ".." && File(name).name == name)
        val dest = File(parent,name)
        if (doc.isDirectory) {
            check(dest.mkdirs() || dest.isDirectory)
            for (child in doc.listFiles()) {
                if (child.isDirectory || child.name.orEmpty().substringAfterLast('.').lowercase() in formats)
                    copy(child,dest,depth+1)
            }
        } else {
            val stamp = doc.lastModified()
            if (stamp > 0 && dest.isFile && dest.lastModified() == stamp && dest.length() == doc.length()) return dest
            val temp = File.createTempFile("import", ".part", parent)
            try {
                requireNotNull(host.contentResolver.openInputStream(doc.uri)).use { input ->
                    temp.outputStream().use { output -> input.copyTo(output) }
                }
                if (stamp > 0) temp.setLastModified(stamp)
                check(temp.renameTo(dest))
            } finally { temp.delete() }
        }
        return dest
    }

    @ActivityCallback fun picked(invoke: Invoke, result: ActivityResult) {
        val data = result.data
        val folder = invoke.parseArgs(Options::class.java).kind == "folders"
        thread {
            try {
                val paths = JSONArray()
                if (result.resultCode == Activity.RESULT_OK && data != null) {
                    val clip = data.clipData
                    val uris = if (clip == null) listOfNotNull(data.data)
                        else (0 until clip.itemCount).map { requireNotNull(clip.getItemAt(it).uri) }
                    for (uri in uris) {
                        require(uri.scheme == "content")
                        val source = if (folder) DocumentFile.fromTreeUri(host,uri) else DocumentFile.fromSingleUri(host,uri)
                        val parent = File(host.filesDir,"imports/" + UUID.nameUUIDFromBytes(uri.toString().toByteArray()))
                        check(parent.mkdirs() || parent.isDirectory)
                        if (folder) host.contentResolver.takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        val local = copy(requireNotNull(source),parent,0)
                        if (folder) folders.edit().putString(local.absolutePath,uri.toString()).apply()
                        paths.put(local.absolutePath)
                    }
                }
                invoke.resolve(JSObject().apply { put("paths",paths) })
            } catch (e: Exception) { invoke.reject(e.message ?: "Could not import selection") }
        }
    }

    @Command fun exportPlaylist(invoke: Invoke) {
        val args = invoke.parseArgs(Options::class.java)
        startActivityForResult(invoke,Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "audio/x-mpegurl"
            putExtra(Intent.EXTRA_TITLE,args.name + ".m3u8")
        },"exported")
    }

    @ActivityCallback fun exported(invoke: Invoke, result: ActivityResult) {
        val path = invoke.parseArgs(Options::class.java).path
        thread {
            try {
                val uri = result.data?.data
                val saved = result.resultCode == Activity.RESULT_OK && uri != null
                if (saved) {
                    requireNotNull(host.contentResolver.openOutputStream(requireNotNull(uri),"wt")).use { out ->
                        File(path).inputStream().use { it.copyTo(out) }
                    }
                }
                invoke.resolve(JSObject().apply { put("saved",saved) })
            } catch (e: Exception) { invoke.reject(e.message ?: "Could not export playlist") }
        }
    }
}
