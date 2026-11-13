package space.wavedot.presentation.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import space.wavedot.core.common.toWavedotError
import space.wavedot.core.domain.library.ArtworkChange
import space.wavedot.core.domain.library.EditTrack
import space.wavedot.core.domain.library.TrackEdit
import space.wavedot.core.domain.library.TrackEditRepository
import space.wavedot.core.domain.library.withEdits
import space.wavedot.core.model.MediaId
import space.wavedot.core.model.Track

data class TrackEditorSession(
    val original: Track,
    val shown: Track,
    val edited: Boolean,
    val saving: Boolean = false,
    val error: String? = null,
)

data class TrackEditorUiState(
    val edits: Map<MediaId, TrackEdit> = emptyMap(),
    val session: TrackEditorSession? = null,
)

sealed interface TrackEditorIntent {
    data class Open(val track: Track) : TrackEditorIntent
    data object Close : TrackEditorIntent
    data class Save(val title: String, val artists: String, val artwork: ArtworkChange) : TrackEditorIntent
    data object Reset : TrackEditorIntent
}

class TrackEditorViewModel(
    repository: TrackEditRepository,
    private val editTrack: EditTrack,
) : ViewModel() {
    private val opened = MutableStateFlow<Track?>(null)
    private val progress = MutableStateFlow(Progress())

    val state: StateFlow<TrackEditorUiState> = combine(repository.observeAll(), opened, progress) { edits, track, current ->
        TrackEditorUiState(
            edits = edits,
            session = track?.let {
                TrackEditorSession(
                    original = it,
                    shown = it.withEdits(edits),
                    edited = it.id in edits,
                    saving = current.saving,
                    error = current.error,
                )
            },
        )
    }.stateIn(viewModelScope, SharingStarted.Eagerly, TrackEditorUiState())

    fun onIntent(intent: TrackEditorIntent) {
        when (intent) {
            is TrackEditorIntent.Open -> {
                progress.value = Progress()
                opened.value = intent.track
            }
            TrackEditorIntent.Close -> opened.value = null
            is TrackEditorIntent.Save -> run { session ->
                editTrack(session.shown, intent.title, intent.artists, intent.artwork)
            }
            TrackEditorIntent.Reset -> run { session -> editTrack.reset(session.original.id) }
        }
    }

    private fun run(block: suspend (TrackEditorSession) -> Unit) {
        val session = state.value.session ?: return
        if (session.saving) return
        progress.value = Progress(saving = true)
        viewModelScope.launch {
            try {
                block(session)
                opened.update { if (it?.id == session.original.id) null else it }
                progress.value = Progress()
            } catch (e: CancellationException) {
                throw e
            } catch (t: Throwable) {
                progress.value = Progress(error = t.toWavedotError().message)
            }
        }
    }

    private data class Progress(val saving: Boolean = false, val error: String? = null)
}
