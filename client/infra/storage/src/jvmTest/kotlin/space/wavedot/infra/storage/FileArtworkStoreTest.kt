package space.wavedot.infra.storage

import kotlinx.coroutines.test.runTest
import space.wavedot.core.common.WavedotException
import java.io.File
import java.nio.file.Files
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class FileArtworkStoreTest {
    private val root = Files.createTempDirectory("artwork").toFile()
    private val covers = File(root, "covers")
    private val store = FileArtworkStore(covers)
    private val png = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3)

    @AfterTest
    fun cleanUp() {
        root.deleteRecursively()
    }

    private fun source(name: String, bytes: ByteArray) = File(root, name).apply { writeBytes(bytes) }.path

    @Test
    fun copiesImageIntoStore() = runTest {
        val stored = File(store.import(source("picked.bin", png)))

        assertEquals(covers.absoluteFile, stored.parentFile)
        assertTrue(stored.name.endsWith(".png"))
        assertContentEquals(png, stored.readBytes())
    }

    @Test
    fun rejectsFilesThatAreNotImages() = runTest {
        assertFailsWith<WavedotException> { store.import(source("notes.txt", "hello".encodeToByteArray())) }
        assertFailsWith<WavedotException> { store.import(File(root, "missing.png").path) }
    }

    @Test
    fun rejectsOversizedImages() = runTest {
        assertFailsWith<WavedotException> { store.import(source("huge.png", png + ByteArray(21 * 1024 * 1024))) }
    }

    @Test
    fun discardsOnlyItsOwnFiles() = runTest {
        val stored = store.import(source("picked.png", png))
        val outside = source("keep.png", png)

        store.discard(outside)
        store.discard("https://example.com/cover.png")
        store.discard(stored)

        assertTrue(File(outside).exists())
        assertFalse(File(stored).exists())
    }
}
