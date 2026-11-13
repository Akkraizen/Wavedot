package space.wavedot.ui.library

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import io.github.vinceglb.filekit.FileKit
import io.github.vinceglb.filekit.dialogs.FileKitType
import io.github.vinceglb.filekit.dialogs.openFilePicker
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import space.wavedot.ui.designsystem.WavedotIcons

@Composable
actual fun ImagePickerButton(onPicked: (String) -> Unit) {
    val latest by rememberUpdatedState(onPicked)
    val scope = rememberCoroutineScope()
    var expanded by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var canPaste by remember { mutableStateOf(false) }
    fun pick(source: suspend () -> String?) {
        expanded = false
        busy = true
        scope.launch {
            try {
                source()?.let(latest)
            } finally {
                busy = false
            }
        }
    }
    Box {
        ChooseImageButton(
            onClick = {
                canPaste = ClipboardImage.hasImage(ClipboardImage.current())
                expanded = true
            },
            enabled = !busy,
        )
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }, shape = MaterialTheme.shapes.large) {
            DropdownMenuItem(
                text = { Text("Choose a file…") },
                leadingIcon = { Icon(WavedotIcons.FolderFilled, contentDescription = null) },
                onClick = { pick { FileKit.openFilePicker(type = FileKitType.Image)?.file?.absolutePath } },
            )
            DropdownMenuItem(
                text = { Text("Paste from clipboard") },
                leadingIcon = { Icon(WavedotIcons.ContentPaste, contentDescription = null) },
                enabled = canPaste,
                onClick = { pick { withContext(Dispatchers.IO) { ClipboardImage.export(ClipboardImage.current()) } } },
            )
        }
    }
}
