package space.wavedot.core.domain.library

import kotlinx.coroutines.test.runTest
import space.wavedot.core.model.ArtistRef
import space.wavedot.core.model.Artwork
import space.wavedot.core.testing.InMemoryArtworkStore
import space.wavedot.core.testing.InMemoryTrackEditRepository
import space.wavedot.core.testing.TestTracks
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class EditTrackTest {
    private val edits = InMemoryTrackEditRepository()
    private val artwork = InMemoryArtworkStore()
    private val editTrack = EditTrack(edits, artwork) { 7L }
    private val original = TestTracks.track("1").copy(
        title = "Song",
        artists = listOf(ArtistRef(null, "Band")),
        artwork = Artwork("https://img/1.jpg"),
    )

    private fun shown() = original.withEdits(edits.edits.value)

    @Test
    fun storesOnlyChangedFields() = runTest {
        editTrack(original, "  Better   song ", "Band", ArtworkChange.Keep)

        assertEquals(TrackEdit(title = "Better song"), edits.edits.value[original.id])
        assertEquals("Better song", shown().title)
        assertEquals("Band", shown().artistLine)
    }

    @Test
    fun splitsArtistsByComma() = runTest {
        editTrack(original, "Song", "Band, Guest ,  ", ArtworkChange.Keep)
        assertEquals(listOf("Band", "Guest"), shown().artists.map { it.name })
    }

    @Test
    fun keepsEarlierEditsWhenFieldIsUnchanged() = runTest {
        editTrack(original, "Renamed", "Band", ArtworkChange.Keep)
        editTrack(shown(), "Renamed", "Other", ArtworkChange.Keep)

        assertEquals(TrackEdit(title = "Renamed", artists = listOf("Other")), edits.edits.value[original.id])
    }

    @Test
    fun replacesArtworkAndDiscardsThePreviousFile() = runTest {
        editTrack(original, "Song", "Band", ArtworkChange.Replace("/a.png"))
        val first = shown().artwork!!.url
        editTrack(shown(), "Song", "Band", ArtworkChange.Replace("/b.png"))

        val second = shown().artwork!!.url
        assertEquals(setOf(second), artwork.stored)
        assertTrue(first != second)
    }

    @Test
    fun blankFieldsKeepEditsAndResetRestoresTheOriginal() = runTest {
        editTrack(original, "Renamed", "Band", ArtworkChange.Replace("/a.png"))
        editTrack(shown(), "", "", ArtworkChange.Reset)

        assertEquals("Renamed", shown().title)
        editTrack.reset(original.id)

        assertNull(edits.edits.value[original.id])
        assertEquals(original, shown())
        assertTrue(artwork.stored.isEmpty())
    }
}
