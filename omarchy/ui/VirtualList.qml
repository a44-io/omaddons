import QtQuick
import QtQuick.Controls

// A long list (more than 50 rows; design doc §5.5): a ListView that builds only the rows
// in view and reuses them, and keeps the cursor's row in view as j/k move it. The frame
// asks rowItem(i), which is null for a row not built yet: it scrolls through
// `positionCursor()` here, never by mapping a delegate that may not exist.
ListView {
  id: root

  // The row the frame's cursor is on; -1 is none.
  property int cursor: -1
  // The cursor follows its row through a refresh (PanelView.followCursor): not a move, so
  // the list doesn't scroll to it.
  property bool still: false
  // Its rows, each with a `key`, where they may be read again (omad-yyrsd), in place of
  // `model`: the row at the top of the view stays there, since a ListView handed a new
  // model goes back to its start.
  property var rows: null
  // What the player lists (the client, the filter, the order), as text: a change of it
  // starts from the top.
  property string listing: ""
  // The rows built over the list's life: the delegate-reuse test reads it.
  property int built: 0

  // The rows in the list now, until onRowsChanged hands it the new ones.
  property var held: []

  clip: true
  reuseItems: true
  cacheBuffer: 0
  boundsBehavior: Flickable.StopAtBounds
  ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

  Accessible.role: Accessible.List

  function rowItem(i) {
    return i >= 0 && i < count ? itemAtIndex(i) : null
  }

  // The cursor's row brought into view, the least scroll that shows it whole. A row
  // grows when it becomes the cursor's (its actions show, 1n2p.38): while the move
  // settles, a change of the list's height positions it again; a scroll after that is
  // the player's, never undone.
  function positionCursor() {
    if (cursor < 0 || cursor >= count) return
    positionViewAtIndex(cursor, ListView.Contain)
    settling.restart()
  }

  Timer {
    id: settling
    interval: 250
  }

  onContentHeightChanged: if (settling.running && cursor >= 0 && cursor < count) positionViewAtIndex(cursor, ListView.Contain)

  onCursorChanged: if (!still) positionCursor()

  onListingChanged: positionViewAtBeginning()
  onRowsChanged: {
    // The row at the top of the view (the one below, in the space between two), and how
    // far it is scrolled out; none at the list's own top, where new rows show.
    var top = -1
    if (!atYBeginning) {
      top = indexAt(0, contentY)
      if (top < 0) top = indexAt(0, contentY + spacing)
    }
    var item = top >= 0 && top < held.length ? itemAtIndex(top) : null
    var key = item ? held[top].key : ""
    var out = item ? contentY - item.y : 0
    held = rows || []
    model = held
    if (!item || count === 0) return
    for (var i = 0; i < held.length; i++) if (held[i].key === key) top = i
    positionViewAtIndex(Math.min(top, count - 1), ListView.Beginning)
    contentY = Math.min(contentY + out, originY + Math.max(0, contentHeight - height))
  }
}
