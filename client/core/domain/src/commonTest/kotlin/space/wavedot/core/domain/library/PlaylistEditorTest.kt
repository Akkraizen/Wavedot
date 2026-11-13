package space.wavedot.core.domain.library

import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import space.wavedot.core.common.WavedotException
import space.wavedot.core.testing.InMemoryArtworkStore
import space.wavedot.core.testing.InMemoryPlaylistRepository
import space.wavedot.core.testing.TestTracks
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class PlaylistEditorTest {
    private val repository = InMemoryPlaylistRepository()
    private var now = 100L
    private var nextId = 0
    private val artwork = InMemoryArtworkStore()
    private val editor = PlaylistEditor(repository, { now }, artwork, { "p${++nextId}" })

    @Test
    fun createsPlaylistWithNormalizedTitleAndUniqueTracks() = runTest {
        val tracks = TestTracks.tracks(2)
        val id = editor.create("  Road   trip ", tracks + tracks.first())

        val details = repository.observe(id).first()!!
        assertEquals("Road trip", details.summary.title)
        assertEquals(tracks, details.tracks)
    }

    @Test
    fun blankTitleFallsBackToDefault() = runTest {
        val id = editor.create("   ")
        assertEquals(PlaylistEditor.DEFAULT_TITLE, repository.observe(id).first()!!.summary.title)
    }

    @Test
    fun addSkipsTracksAlreadyInPlaylist() = runTest {
        val tracks = TestTracks.tracks(3)
        val id = editor.create("Mix", tracks.take(1))

        assertEquals(2, editor.add(id, tracks))
        assertEquals(0, editor.add(id, tracks))
        assertEquals(tracks, repository.observe(id).first()!!.tracks)
    }

    @Test
    fun toggleAddsMissingTracksThenRemovesAll() = runTest {
        val tracks = TestTracks.tracks(2)
        val id = editor.create("Mix", tracks.take(1))

        assertTrue(editor.toggle(id, tracks))
        assertEquals(tracks, repository.observe(id).first()!!.tracks)

        assertFalse(editor.toggle(id, tracks))
        assertEquals(emptyList(), repository.observe(id).first()!!.tracks)
    }

    @Test
    fun renameKeepsTitleWhenBlankAndUpdatesTimestamp() = runTest {
        val id = editor.create("Mix")
        now = 200
        editor.rename(id, " ")
        assertEquals("Mix", repository.observe(id).first()!!.summary.title)

        editor.rename(id, "Evening")
        val summary = repository.observe(id).first()!!.summary
        assertEquals("Evening", summary.title)
        assertEquals(200, summary.updatedAt)
    }

    @Test
    fun deleteRemovesPlaylist() = runTest {
        val id = editor.create("Mix")
        editor.delete(id)
        assertNull(repository.observe(id).first())
    }

    @Test
    fun addingToMissingPlaylistFails() = runTest {
        assertFailsWith<WavedotException> { editor.add("missing", TestTracks.tracks(1)) }
    }

    @Test
    fun updateChangesTitleAuthorAndCover() = runTest {
        val id = editor.create("Mix", TestTracks.tracks(2))
        editor.update(id, "  Night  drive ", " Igor ", ArtworkChange.Replace("/pictures/cover.png"))

        val summary = repository.summary(id)!!
        assertEquals("Night drive", summary.title)
        assertEquals("Igor", summary.author)
        assertEquals(listOf(summary.coverUrl!!), summary.covers)
        assertEquals(setOf(summary.coverUrl), artwork.stored)
    }

    @Test
    fun updateKeepsTitleWhenBlankAndClearsAuthor() = runTest {
        val id = editor.create("Mix")
        editor.update(id, "Mix", "Igor", ArtworkChange.Keep)
        editor.update(id, "   ", "  ", ArtworkChange.Keep)

        val summary = repository.summary(id)!!
        assertEquals("Mix", summary.title)
        assertNull(summary.author)
    }

    @Test
    fun replacingOrResettingCoverDiscardsThePreviousFile() = runTest {
        val id = editor.create("Mix")
        editor.update(id, "Mix", "", ArtworkChange.Replace("a.png"))
        editor.update(id, "Mix", "", ArtworkChange.Replace("b.png"))
        assertEquals(listOf(repository.summary(id)!!.coverUrl), artwork.stored.toList())

        editor.update(id, "Mix", "", ArtworkChange.Reset)
        assertNull(repository.summary(id)!!.coverUrl)
        assertTrue(artwork.stored.isEmpty())
    }

    @Test
    fun deletingPlaylistDiscardsItsCover() = runTest {
        val id = editor.create("Mix")
        editor.update(id, "Mix", "", ArtworkChange.Replace("a.png"))
        editor.delete(id)
        assertTrue(artwork.stored.isEmpty())
    }

    @Test
    fun newPlaylistsGoFirstAndCanBeMoved() = runTest {
        val first = editor.create("One")
        val second = editor.create("Two")
        val third = editor.create("Three")
        assertEquals(listOf(third, second, first), repository.observeAll().first().map { it.id })

        editor.move(third, 2)
        assertEquals(listOf(second, first, third), repository.observeAll().first().map { it.id })
    }

    @Test
    fun movesTrackWithinPlaylist() = runTest {
        val tracks = TestTracks.tracks(3)
        val id = editor.create("Mix", tracks)
        editor.moveTrack(id, tracks[2].id, 0)
        assertEquals(listOf(tracks[2], tracks[0], tracks[1]), repository.observe(id).first()!!.tracks)
    }

    @Test
    fun movingInMissingPlaylistFails() = runTest {
        assertFailsWith<WavedotException> { editor.move("missing", 0) }
    }
}
