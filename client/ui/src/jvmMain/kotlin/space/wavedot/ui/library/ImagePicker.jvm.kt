package space.wavedot.ui.library

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import java.awt.FileDialog
import java.awt.Frame
import java.io.File

private val IMAGE_EXTENSIONS = setOf("png", "jpg", "jpeg", "webp", "gif")

@Composable
actual fun rememberImagePicker(onPicked: (String) -> Unit): () -> Unit {
    val latest by rememberUpdatedState(onPicked)
    return remember {
        {
            val dialog = FileDialog(null as Frame?, "Choose an image", FileDialog.LOAD).apply {
                file = IMAGE_EXTENSIONS.joinToString(";") { "*.$it" }
                setFilenameFilter { _, name -> name.substringAfterLast('.').lowercase() in IMAGE_EXTENSIONS }
                isVisible = true
            }
            val name = dialog.file
            val directory = dialog.directory
            dialog.dispose()
            if (name != null && directory != null) latest(File(directory, name).absolutePath)
        }
    }
}
