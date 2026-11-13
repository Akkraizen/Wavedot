package space.wavedot.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import space.wavedot.core.domain.library.ArtworkChange
import space.wavedot.presentation.library.CollectionDetails
import space.wavedot.ui.designsystem.PlaylistCover
import space.wavedot.ui.designsystem.WavedotIcons

@Composable
fun PlaylistEditDialog(
    details: CollectionDetails,
    onConfirm: (title: String, author: String, cover: ArtworkChange) -> Unit,
    onDismiss: () -> Unit,
) {
    var title by remember { mutableStateOf(details.title) }
    var author by remember { mutableStateOf(details.author.orEmpty()) }
    var cover by remember { mutableStateOf<ArtworkChange>(ArtworkChange.Keep) }
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(WavedotIcons.Edit, contentDescription = null) },
        title = { Text("Edit playlist") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                ArtworkField(cover, details.customCover != null, { cover = it }) { change ->
                    PlaylistCover(
                        seed = title,
                        size = 96.dp,
                        covers = when (change) {
                            ArtworkChange.Keep -> details.covers
                            ArtworkChange.Reset -> details.trackCovers
                            is ArtworkChange.Replace -> listOf(change.source)
                        },
                    )
                }
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = { Text("Name") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = author,
                    onValueChange = { author = it },
                    label = { Text("Author") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = { onConfirm(title, author, cover) }, enabled = title.isNotBlank()) { Text("Save") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel") }
        },
    )
}
