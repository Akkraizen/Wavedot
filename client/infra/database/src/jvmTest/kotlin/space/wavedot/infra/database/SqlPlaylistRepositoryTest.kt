package space.wavedot.infra.database

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import space.wavedot.core.domain.library.TrackEdit
import space.wavedot.core.model.Artwork
import space.wavedot.core.testing.TestTracks
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.time.Duration.Companion.seconds

class SqlPlaylistRepositoryTest {
    private val database = createJvmDatabase(null)
    private val repository = SqlPlaylistRepository(database, Dispatchers.Unconfined)
    private val tracks = TestTracks.tracks(5).mapIndexed { index, track -> track.copy(artwork = Artwork("cover-$index")) }

    @Test
    fun keepsTracksInInsertionOrderWithoutDuplicates() = runTest {
        repository.create("p", "Mix", 1)
        assertEquals(2, repository.add("p", tracks.take(2), 2))
        assertEquals(1, repository.add("p", listOf(tracks[1], tracks[2]), 3))

        val details = repository.observe("p").first()!!
        assertEquals(tracks.take(3), details.tracks)
        assertEquals(3, details.summary.trackCount)
        assertEquals(540.seconds, details.summary.duration)
        assertEquals(3, details.summary.updatedAt)
    }

    @Test
    fun summariesCarryCoversAndPutNewPlaylistsFirst() = runTest {
        repository.create("a", "First", 1)
        repository.create("b", "Second", 2)
        repository.add("a", tracks, 5)

        val summaries = repository.observeAll().first()
        assertEquals(listOf("b", "a"), summaries.map { it.id })
        assertEquals(listOf("cover-0", "cover-1", "cover-2", "cover-3"), summaries.last().covers)
        assertEquals(0, summaries.first().trackCount)
    }

    @Test
    fun appendsAfterRemovedTracks() = runTest {
        repository.create("p", "Mix", 1)
        repository.add("p", tracks.take(3), 2)
        repository.remove("p", listOf(tracks[0].id, tracks[2].id), 3)
        repository.add("p", listOf(tracks[3], tracks[0]), 4)

        assertEquals(listOf(tracks[1], tracks[3], tracks[0]), repository.observe("p").first()!!.tracks)
    }

    @Test
    fun reportsMembershipAcrossPlaylists() = runTest {
        repository.create("a", "A", 1)
        repository.create("b", "B", 1)
        repository.add("a", tracks.take(2), 2)
        repository.add("b", tracks.drop(1).take(1), 2)

        val ids = tracks.take(2).map { it.id }
        assertEquals(mapOf("a" to 2, "b" to 1), repository.observeContaining(ids).first())
        assertEquals(setOf(tracks[1].id), repository.contained("b", ids))
    }

    @Test
    fun renamesAndDeletes() = runTest {
        repository.create("p", "Mix", 1)
        repository.add("p", tracks.take(1), 2)
        repository.rename("p", "Evening", 3)
        assertEquals("Evening", repository.observe("p").first()!!.summary.title)

        repository.delete("p")
        assertNull(repository.observe("p").first())
        assertTrue(repository.observeContaining(listOf(tracks[0].id)).first().isEmpty())
    }

    @Test
    fun movesPlaylists() = runTest {
        listOf("a", "b", "c").forEach { repository.create(it, it, 1) }
        repository.move("c", 2)
        assertEquals(listOf("b", "a", "c"), repository.observeAll().first().map { it.id })
        repository.move("a", 0)
        assertEquals(listOf("a", "b", "c"), repository.observeAll().first().map { it.id })
        repository.create("d", "d", 2)
        assertEquals(listOf("d", "a", "b", "c"), repository.observeAll().first().map { it.id })
    }

    @Test
    fun movesTracksInsidePlaylist() = runTest {
        repository.create("p", "Mix", 1)
        repository.add("p", tracks.take(4), 2)
        repository.moveTrack("p", tracks[0].id, 2, 3)
        assertEquals(listOf(tracks[1], tracks[2], tracks[0], tracks[3]), repository.observe("p").first()!!.tracks)
        repository.moveTrack("p", tracks[3].id, 0, 4)
        assertEquals(listOf(tracks[3], tracks[1], tracks[2], tracks[0]), repository.observe("p").first()!!.tracks)
        repository.add("p", listOf(tracks[4]), 5)
        assertEquals(tracks[4], repository.observe("p").first()!!.tracks.last())
    }

    @Test
    fun storesAuthorAndCustomCover() = runTest {
        repository.create("p", "Mix", 1)
        repository.add("p", tracks.take(2), 2)
        repository.update("p", "Night drive", "Igor", "/covers/p.png", 3)

        val summary = repository.summary("p")!!
        assertEquals("Night drive", summary.title)
        assertEquals("Igor", summary.author)
        assertEquals(listOf("/covers/p.png"), summary.covers)
        assertEquals(summary, repository.observeAll().first().single())

        repository.update("p", "Night drive", null, null, 4)
        assertEquals(listOf("cover-0", "cover-1"), repository.summary("p")!!.covers)
    }

    @Test
    fun coversFollowEditedTrackArtwork() = runTest {
        repository.create("p", "Mix", 1)
        repository.add("p", tracks.take(2), 2)
        SqlTrackEditRepository(database, Dispatchers.Unconfined).save(tracks[0].id, TrackEdit(artworkUrl = "edited"), 3)

        assertEquals(listOf("edited", "cover-1"), repository.observeAll().first().single().covers)
    }
}
