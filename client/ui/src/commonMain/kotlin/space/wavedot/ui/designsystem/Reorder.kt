package space.wavedot.ui.designsystem

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex

@Stable
class ReorderState<T> internal constructor(
    initial: List<T>,
    private val keyOf: (T) -> Any,
    private val bounds: () -> Map<Any, Rect>,
) {
    var items: List<T> by mutableStateOf(initial)
        private set
    var draggedKey: Any? by mutableStateOf(null)
        private set
    var offset: Offset by mutableStateOf(Offset.Zero)
        private set
    private var source: List<T> = initial
    private var committedFrom: List<T>? = null
    private var staleSlot: Offset? = null
    internal var onMove: (T, Int) -> Unit = { _, _ -> }

    internal fun sync(latest: List<T>) {
        if (latest == source) return
        source = latest
        if (draggedKey == null && committedFrom != latest) {
            committedFrom = null
            items = latest
        }
    }

    fun start(key: Any) {
        if (items.none { keyOf(it) == key }) return
        draggedKey = key
        offset = Offset.Zero
        staleSlot = null
    }

    fun drag(delta: Offset) {
        val key = draggedKey ?: return
        offset += delta
        val layout = bounds()
        val current = layout[key] ?: return
        if (staleSlot == current.topLeft) return
        staleSlot = null
        val center = current.center + offset
        val targetKey = items.map(keyOf).firstOrNull { it != key && layout[it]?.contains(center) == true } ?: return
        val target = layout.getValue(targetKey)
        val from = items.indexOfFirst { keyOf(it) == key }
        val to = items.indexOfFirst { keyOf(it) == targetKey }
        items = items.toMutableList().apply { add(to, removeAt(from)) }
        offset += current.topLeft - target.topLeft
        staleSlot = current.topLeft
    }

    fun end() {
        val key = draggedKey ?: return
        draggedKey = null
        offset = Offset.Zero
        val moved = items.firstOrNull { keyOf(it) == key } ?: return
        val from = source.indexOfFirst { keyOf(it) == key }
        val to = items.indexOf(moved)
        if (from == to) {
            items = source
            return
        }
        committedFrom = source
        onMove(moved, to)
    }

    fun isDragging(key: Any): Boolean = draggedKey == key
}

@Composable
fun <T> rememberListReorderState(
    items: List<T>,
    listState: LazyListState,
    key: (T) -> Any,
    onMove: (T, Int) -> Unit,
): ReorderState<T> {
    val state = remember(listState) {
        ReorderState(items, key) {
            listState.layoutInfo.visibleItemsInfo.associate { info ->
                info.key to Rect(0f, info.offset.toFloat(), Float.MAX_VALUE, (info.offset + info.size).toFloat())
            }
        }
    }
    val latestMove by rememberUpdatedState(onMove)
    state.onMove = { item, index -> latestMove(item, index) }
    state.sync(items)
    return state
}

@Composable
fun <T> rememberGridReorderState(
    items: List<T>,
    gridState: LazyGridState,
    key: (T) -> Any,
    onMove: (T, Int) -> Unit,
): ReorderState<T> {
    val state = remember(gridState) {
        ReorderState(items, key) {
            gridState.layoutInfo.visibleItemsInfo.associate { info ->
                info.key to Rect(
                    info.offset.x.toFloat(),
                    info.offset.y.toFloat(),
                    (info.offset.x + info.size.width).toFloat(),
                    (info.offset.y + info.size.height).toFloat(),
                )
            }
        }
    }
    val latestMove by rememberUpdatedState(onMove)
    state.onMove = { item, index -> latestMove(item, index) }
    state.sync(items)
    return state
}

fun Modifier.draggedItem(state: ReorderState<*>, key: Any, shape: Shape = RoundedCornerShape(16.dp)): Modifier =
    if (state.isDragging(key)) {
        zIndex(1f).graphicsLayer {
            translationX = state.offset.x
            translationY = state.offset.y
            shadowElevation = 12.dp.toPx()
            this.shape = shape
        }
    } else {
        this
    }

fun Modifier.dragHandle(state: ReorderState<*>, key: Any): Modifier = pointerInput(state, key) {
    detectDragGestures(
        onDragStart = { state.start(key) },
        onDragEnd = { state.end() },
        onDragCancel = { state.end() },
        onDrag = { change, amount ->
            change.consume()
            state.drag(amount)
        },
    )
}

fun Modifier.longPressDrag(state: ReorderState<*>, key: Any): Modifier = pointerInput(state, key) {
    detectDragGesturesAfterLongPress(
        onDragStart = { state.start(key) },
        onDragEnd = { state.end() },
        onDragCancel = { state.end() },
        onDrag = { change, amount ->
            change.consume()
            state.drag(amount)
        },
    )
}
