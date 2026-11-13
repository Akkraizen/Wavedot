package space.wavedot.ui.library

import androidx.compose.runtime.Composable

@Composable
expect fun ImagePickerButton(onPicked: (String) -> Unit)
