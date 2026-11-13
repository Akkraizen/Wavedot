package space.wavedot.presentation.library

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import space.wavedot.core.common.WavedotError
import space.wavedot.core.common.WavedotException
import space.wavedot.core.domain.library.ArtworkChange
import space.wavedot.core.domain.library.ArtworkStore
import space.wavedot.core.domain.library.EditTrack
import space.wavedot.core.testing.InMemoryArtworkStore
import space.wavedot.core.testing.InMemoryTrackEditRepository
import space.wavedot.core.testing.TestTracks
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class TrackEditorViewModelTest {
    private val dispatcher = StandardTestDispatcher()
    private val repository = InMemoryTrackEditRepository()
    private val track = TestTracks.track("1")

    @BeforeTest
    fun setUp() = Dispatchers.setMain(dispatcher)

    @AfterTest
    fun tearDown() = Dispatchers.resetMain()

    private fun viewModel(store: ArtworkStore = InMemoryArtworkStore()) =
        TrackEditorViewModel(repository, EditTrack(repository, store, { 1L }))

    @Test
    fun savingAppliesEditAndClosesEditor() = runTest(dispatcher) {
        val viewModel = viewModel()
        viewModel.onIntent(TrackEditorIntent.Open(track))
        advanceUntilIdle()
        assertFalse(viewModel.state.value.session!!.edited)

        viewModel.onIntent(TrackEditorIntent.Save("New title", "New artist", ArtworkChange.Keep))
        advanceUntilIdle()

        assertNull(viewModel.state.value.session)
        assertEquals("New title", viewModel.state.value.edits[track.id]?.title)

        viewModel.onIntent(TrackEditorIntent.Open(track))
        advanceUntilIdle()
        val session = viewModel.state.value.session!!
        assertTrue(session.edited)
        assertEquals("New title", session.shown.title)
        assertEquals(track, session.original)
    }

    @Test
    fun resetRemovesEdit() = runTest(dispatcher) {
        val viewModel = viewModel()
        viewModel.onIntent(TrackEditorIntent.Open(track))
        advanceUntilIdle()
        viewModel.onIntent(TrackEditorIntent.Save("New title", "", ArtworkChange.Keep))
        advanceUntilIdle()
        viewModel.onIntent(TrackEditorIntent.Open(track))
        advanceUntilIdle()
        viewModel.onIntent(TrackEditorIntent.Reset)
        advanceUntilIdle()

        assertTrue(viewModel.state.value.edits.isEmpty())
        assertNull(viewModel.state.value.session)
    }

    @Test
    fun failedImportKeepsEditorOpenWithError() = runTest(dispatcher) {
        val failing = object : ArtworkStore {
            override suspend fun import(source: String): String = throw WavedotException(WavedotError.Invalid("Not an image"))
            override suspend fun discard(url: String) = Unit
        }
        val viewModel = viewModel(failing)
        viewModel.onIntent(TrackEditorIntent.Open(track))
        advanceUntilIdle()
        viewModel.onIntent(TrackEditorIntent.Save(track.title, "", ArtworkChange.Replace("notes.txt")))
        advanceUntilIdle()

        val session = assertNotNull(viewModel.state.value.session)
        assertEquals("Not an image", session.error)
        assertFalse(session.saving)
    }
}
