package space.wavedot.ui.designsystem

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import space.wavedot.core.domain.library.TrackEdit
import space.wavedot.core.domain.library.withEdits
import space.wavedot.core.model.MediaId
import space.wavedot.core.model.Track

val LocalTrackEdits = compositionLocalOf<Map<MediaId, TrackEdit>> { emptyMap() }

@Composable
@ReadOnlyComposable
fun Track.displayed(): Track = withEdits(LocalTrackEdits.current)
