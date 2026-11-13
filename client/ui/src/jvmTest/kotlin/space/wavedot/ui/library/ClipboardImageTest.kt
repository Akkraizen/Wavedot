package space.wavedot.ui.library

import java.awt.datatransfer.DataFlavor
import java.awt.datatransfer.StringSelection
import java.awt.datatransfer.Transferable
import java.awt.image.BufferedImage
import java.io.File
import java.nio.file.Files
import javax.imageio.ImageIO
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ClipboardImageTest {
    private val directory = Files.createTempDirectory("clipboard").toFile()
    private val picture = File(directory, "cover.png").apply {
        ImageIO.write(BufferedImage(4, 4, BufferedImage.TYPE_INT_RGB), "png", this)
    }

    @AfterTest
    fun cleanUp() {
        directory.deleteRecursively()
    }

    private class Contents(private val flavor: DataFlavor, private val data: Any) : Transferable {
        override fun getTransferDataFlavors(): Array<DataFlavor> = arrayOf(flavor)
        override fun isDataFlavorSupported(flavor: DataFlavor): Boolean = flavor == this.flavor
        override fun getTransferData(flavor: DataFlavor): Any = data
    }

    @Test
    fun writesCopiedPixelsToPng() {
        val contents = Contents(DataFlavor.imageFlavor, BufferedImage(3, 2, BufferedImage.TYPE_INT_RGB))

        assertTrue(ClipboardImage.hasImage(contents))
        val exported = File(assertNotNull(ClipboardImage.export(contents, directory)))
        val image = ImageIO.read(exported)
        assertEquals(3, image.width)
        assertEquals(2, image.height)
    }

    @Test
    fun usesCopiedImageFile() {
        val contents = Contents(DataFlavor.javaFileListFlavor, listOf(File(directory, "notes.txt").apply { writeText("x") }, picture))
        assertEquals(picture.absolutePath, ClipboardImage.export(contents, directory))
    }

    @Test
    fun acceptsQuotedPathsAndFileUris() {
        assertEquals(picture.absolutePath, ClipboardImage.export(StringSelection("\"${picture.absolutePath}\""), directory))
        assertEquals(picture.absolutePath, ClipboardImage.export(StringSelection(picture.toURI().toString()), directory))
    }

    @Test
    fun ignoresTextThatIsNotAnImage() {
        val contents = StringSelection("just some text")
        assertFalse(ClipboardImage.hasImage(contents))
        assertNull(ClipboardImage.export(contents, directory))
        assertNull(ClipboardImage.export(null, directory))
    }
}
