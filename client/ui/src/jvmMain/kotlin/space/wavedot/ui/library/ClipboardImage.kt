package space.wavedot.ui.library

import java.awt.Image
import java.awt.Toolkit
import java.awt.datatransfer.DataFlavor
import java.awt.datatransfer.Transferable
import java.awt.image.BufferedImage
import java.io.File
import java.net.URI
import java.nio.file.Files
import javax.imageio.ImageIO

internal object ClipboardImage {
    private val IMAGE_EXTENSIONS = setOf("png", "jpg", "jpeg", "webp", "gif")

    fun current(): Transferable? = runCatching { Toolkit.getDefaultToolkit().systemClipboard.getContents(null) }.getOrNull()

    fun hasImage(contents: Transferable?): Boolean {
        contents ?: return false
        return contents.isDataFlavorSupported(DataFlavor.imageFlavor) ||
            imageFile(contents) != null ||
            imagePath(contents) != null
    }

    fun export(contents: Transferable?, directory: File = File(System.getProperty("java.io.tmpdir"))): String? {
        contents ?: return null
        imageFile(contents)?.let { return it.absolutePath }
        imagePath(contents)?.let { return it.absolutePath }
        if (!contents.isDataFlavorSupported(DataFlavor.imageFlavor)) return null
        val image = runCatching { contents.getTransferData(DataFlavor.imageFlavor) as? Image }.getOrNull() ?: return null
        val target = Files.createTempFile(directory.toPath(), "wavedot-clipboard-", ".png").toFile().apply { deleteOnExit() }
        return if (ImageIO.write(image.toBufferedImage(), "png", target)) target.absolutePath else null
    }

    private fun imageFile(contents: Transferable): File? {
        if (!contents.isDataFlavorSupported(DataFlavor.javaFileListFlavor)) return null
        val files = runCatching { contents.getTransferData(DataFlavor.javaFileListFlavor) as? List<*> }.getOrNull().orEmpty()
        return files.filterIsInstance<File>().firstOrNull(::isImageFile)
    }

    private fun imagePath(contents: Transferable): File? {
        if (!contents.isDataFlavorSupported(DataFlavor.stringFlavor)) return null
        val text = runCatching { contents.getTransferData(DataFlavor.stringFlavor) as? String }.getOrNull()
            ?.trim()?.removeSurrounding("\"")?.takeIf { it.isNotEmpty() && '\n' !in it } ?: return null
        val file = if (text.startsWith("file:")) runCatching { File(URI(text)) }.getOrNull() else File(text)
        return file?.takeIf(::isImageFile)
    }

    private fun isImageFile(file: File): Boolean = file.isFile && file.extension.lowercase() in IMAGE_EXTENSIONS

    private fun Image.toBufferedImage(): BufferedImage {
        if (this is BufferedImage && type == BufferedImage.TYPE_INT_ARGB) return this
        val width = getWidth(null).coerceAtLeast(1)
        val height = getHeight(null).coerceAtLeast(1)
        return BufferedImage(width, height, BufferedImage.TYPE_INT_ARGB).also { buffered ->
            val graphics = buffered.createGraphics()
            graphics.drawImage(this, 0, 0, null)
            graphics.dispose()
        }
    }
}
