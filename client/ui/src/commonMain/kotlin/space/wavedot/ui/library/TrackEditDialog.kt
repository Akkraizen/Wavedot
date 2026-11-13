package space.wavedot.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import space.wavedot.presentation.library.TrackEditorIntent
import space.wavedot.presentation.library.TrackEditorSession
import space.wavedot.ui.designsystem.Artwork
import space.wavedot.ui.designsystem.WavedotIcons

@Composable
fun TrackEditDialog(session: TrackEditorSession, onIntent: (TrackEditorIntent) -> Unit) {
    val shown = session.shown
    val key = session.original.id
    var title by remember(key) { mutableStateOf(shown.title) }
    var artists by remember(key) { mutableStateOf(shown.artistLine) }
    var artwork by remember(key) { mutableStateOf<ArtworkChange>(ArtworkChange.Keep) }
    val customArtwork = shown.artwork?.url != session.original.artwork?.url
    AlertDialog(
        onDismissRequest = { onIntent(TrackEditorIntent.Close) },
        icon = { Icon(WavedotIcons.Edit, contentDescription = null) },
        title = { Text("Edit track") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                ArtworkField(artwork, customArtwork, { artwork = it }) { change ->
                    Artwork(
                        seed = shown.album?.title ?: shown.title,
                        size = 96.dp,
                        url = when (change) {
                            ArtworkChange.Keep -> shown.artwork?.url
                            ArtworkChange.Reset -> session.original.artwork?.url
                            is ArtworkChange.Replace -> change.source
                        },
                        shape = MaterialTheme.shapes.large,
                    )
                }
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = { Text("Title") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = artists,
                    onValueChange = { artists = it },
                    label = { Text("Artists") },
                    supportingText = { Text("Separate several artists with commas") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                session.error?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
            }
        },
        confirmButton = {
            TextButton(onClick = { onIntent(TrackEditorIntent.Save(title, artists, artwork)) }, enabled = !session.saving) {
                Text("Save")
            }
        },
        dismissButton = {
            Row {
                if (session.edited) {
                    TextButton(onClick = { onIntent(TrackEditorIntent.Reset) }, enabled = !session.saving) { Text("Restore original") }
                }
                TextButton(onClick = { onIntent(TrackEditorIntent.Close) }) { Text("Cancel") }
            }
        },
    )
}
