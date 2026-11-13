package space.wavedot.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import space.wavedot.core.domain.library.ArtworkChange

@Composable
internal fun ArtworkField(
    change: ArtworkChange,
    custom: Boolean,
    onChange: (ArtworkChange) -> Unit,
    preview: @Composable (ArtworkChange) -> Unit,
) {
    Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
        preview(change)
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            ImagePickerButton { onChange(ArtworkChange.Replace(it)) }
            val canReset = change is ArtworkChange.Replace || (custom && change == ArtworkChange.Keep)
            if (canReset) {
                TextButton(onClick = { onChange(if (custom) ArtworkChange.Reset else ArtworkChange.Keep) }, shapes = ButtonDefaults.shapes()) {
                    Text("Use original")
                }
            }
        }
    }
}
