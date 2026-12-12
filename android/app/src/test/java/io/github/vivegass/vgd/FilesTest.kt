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
            "aiff" to "audio/aiff",
            "aif" to "audio/aiff",
            "ape" to "audio/x-ape",
            "wv" to "audio/x-wavpack",
        )
        for ((ext, mime) in cases) {
            val audio = File("/storage/emulated/0/Music/Artist - Title.$ext")
            assertEquals(mime, Files.mime(audio))
            assertEquals(audio, Files.main(listOf("/storage/emulated/0/Music/cover.jpg", audio.path)))
        }
    }

    @Test
    fun lastExtensionWinsAndIsCaseInsensitive() {
        assertEquals("audio/aiff", Files.mime(File("/storage/emulated/0/Music/Artist - Title.AIFF")))
        // The final suffix is the real container: a lossless-looking name inside an MP3 must not win.
        val misleading = File("/storage/emulated/0/Music/Artist - Title.flac.mp3")
        assertEquals("audio/mpeg", Files.mime(misleading))
        assertEquals(misleading, Files.main(listOf("/storage/emulated/0/Music/cover.jpg", misleading.path)))
    }

    @Test
    fun mainFallsBackToFirstFileWhenNothingIsMedia() {
        val report = File("/storage/emulated/0/Download/source.txt")
        assertEquals(report, Files.main(listOf(report.path, "/storage/emulated/0/Download/cover.jpg")))
    }
}
