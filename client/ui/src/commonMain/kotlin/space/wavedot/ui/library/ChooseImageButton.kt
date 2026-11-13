package space.wavedot.ui.library

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import space.wavedot.ui.designsystem.WavedotIcons

@Composable
internal fun ChooseImageButton(onClick: () -> Unit, enabled: Boolean = true) {
    FilledTonalButton(onClick = onClick, enabled = enabled, shapes = ButtonDefaults.shapes()) {
        Icon(WavedotIcons.Image, contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
        Text("Choose image", Modifier.padding(start = ButtonDefaults.IconSpacing))
    }
}
