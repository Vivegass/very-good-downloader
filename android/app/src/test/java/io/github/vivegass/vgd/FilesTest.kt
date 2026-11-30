package io.github.vivegass.vgd

import io.github.vivegass.vgd.ui.Files
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

class FilesTest {
    @Test
    fun actualAudioExtensionDeterminesMimeAndMainFile() {
        val cases = mapOf(
            "opus" to "audio/ogg",
            "ogg" to "audio/ogg",
            "m4a" to "audio/mp4",
            "mp3" to "audio/mpeg",
            "flac" to "audio/flac",
        )
        for ((ext, mime) in cases) {
            val audio = File("/storage/emulated/0/Music/Artist - Title.$ext")
            assertEquals(mime, Files.mime(audio))
            assertEquals(audio, Files.main(listOf("/storage/emulated/0/Music/cover.jpg", audio.path)))
        }
    }
}
