package space.wavedot.infra.storage

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import space.wavedot.core.common.WavedotError
import space.wavedot.core.common.WavedotException
import space.wavedot.core.domain.library.ArtworkStore
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.util.UUID

class FileArtworkStore(
    directory: File,
    private val open: (String) -> InputStream? = { path -> File(path).takeIf(File::isFile)?.inputStream() },
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ArtworkStore {
    private val directory = directory.absoluteFile

    override suspend fun import(source: String): String = withContext(dispatcher) {
        val bytes = open(source)?.use { it.readAtMost(MAX_BYTES) }
            ?: throw WavedotException(WavedotError.NotFound("image $source"))
        val format = ImageFormat.detect(bytes)
            ?: throw WavedotException(WavedotError.Invalid("Choose a PNG, JPEG, WebP or GIF image"))
        directory.mkdirs()
        val target = File(directory, "${UUID.randomUUID()}.${format.extension}")
        target.writeBytes(bytes)
        target.path
    }

    override suspend fun discard(url: String): Unit = withContext(dispatcher) {
        val file = File(url)
        if (file.isAbsolute && file.canonicalFile.parentFile == directory.canonicalFile) file.delete()
    }

    private fun InputStream.readAtMost(limit: Int): ByteArray {
        val output = ByteArrayOutputStream()
        val buffer = ByteArray(BUFFER_SIZE)
        while (true) {
            val read = read(buffer)
            if (read < 0) return output.toByteArray()
            output.write(buffer, 0, read)
            if (output.size() > limit) {
                throw WavedotException(WavedotError.Invalid("Images larger than ${limit / MEGABYTE} MB are not supported"))
            }
        }
    }

    private enum class ImageFormat(val extension: String, private val matches: (ByteArray) -> Boolean) {
        PNG("png", { it.startsWith(0x89, 0x50, 0x4E, 0x47) }),
        JPEG("jpg", { it.startsWith(0xFF, 0xD8, 0xFF) }),
        GIF("gif", { it.startsWith(0x47, 0x49, 0x46, 0x38) }),
        WEBP("webp", { it.startsWith(0x52, 0x49, 0x46, 0x46) && it.size > 12 && String(it, 8, 4, Charsets.US_ASCII) == "WEBP" }),
        ;

        companion object {
            fun detect(bytes: ByteArray): ImageFormat? = entries.firstOrNull { it.matches(bytes) }
        }
    }

    private companion object {
        const val MEGABYTE = 1024 * 1024
        const val MAX_BYTES = 20 * MEGABYTE
        const val BUFFER_SIZE = 64 * 1024
    }
}

private fun ByteArray.startsWith(vararg prefix: Int): Boolean =
    size >= prefix.size && prefix.indices.all { this[it] == prefix[it].toByte() }
