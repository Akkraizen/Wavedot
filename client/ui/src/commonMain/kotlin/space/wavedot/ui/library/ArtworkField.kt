package space.wavedot.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import space.wavedot.core.domain.library.ArtworkChange
import space.wavedot.ui.designsystem.WavedotIcons

@Composable
internal fun ArtworkField(
    change: ArtworkChange,
    custom: Boolean,
    onChange: (ArtworkChange) -> Unit,
    preview: @Composable (ArtworkChange) -> Unit,
) {
    val pick = rememberImagePicker { onChange(ArtworkChange.Replace(it)) }
    Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
        preview(change)
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            FilledTonalButton(onClick = pick, shapes = ButtonDefaults.shapes()) {
                Icon(WavedotIcons.Image, contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
                Text("Choose image", Modifier.padding(start = ButtonDefaults.IconSpacing))
            }
            val canReset = change is ArtworkChange.Replace || (custom && change == ArtworkChange.Keep)
            if (canReset) {
                TextButton(onClick = { onChange(if (custom) ArtworkChange.Reset else ArtworkChange.Keep) }, shapes = ButtonDefaults.shapes()) {
                    Text("Use original")
                }
            }
        }
    }
}
