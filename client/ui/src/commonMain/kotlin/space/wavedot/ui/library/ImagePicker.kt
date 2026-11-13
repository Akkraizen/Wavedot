package space.wavedot.ui.library

import androidx.compose.runtime.Composable

@Composable
expect fun rememberImagePicker(onPicked: (String) -> Unit): () -> Unit
