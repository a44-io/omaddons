import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import ".."
import "../Model.js" as Model

// A view with nothing to show (design doc §6.4, §5.5): a 24 px glyph in the muted
// colour, the sentence, an optional detail, and its action, then at most a second (the
// take-over sentence's Not now, omad-8c50i.39). A button a key presses names the key in
// its tooltip and its description, never beside it (omad-8c50i.46).
Item {
  id: root

  property string glyph: ""
  property string sentence: ""
  property string detail: ""
  property string actionText: ""
  property string actionTooltip: ""
  property string secondText: ""
  property string secondTooltip: ""

  property color foreground: Commons.Color.foreground
  property color dim: Model.dimColor(foreground, Commons.Color.popups.background)
  property color muted: Commons.Color.muted
  property string fontFamily: Style.font.family

  signal action()
  signal second()

  implicitWidth: 400
  implicitHeight: column.implicitHeight + Style.spacing.xl * 2

  Accessible.role: Accessible.StaticText
  Accessible.name: sentence + (detail !== "" ? ". " + detail : "")

  Column {
    id: column
    x: Style.spacing.lg
    y: Style.spacing.xl
    width: root.width - Style.spacing.lg * 2
    spacing: Style.spacing.md

    Text {
      objectName: "emptyGlyph"
      visible: root.glyph !== ""
      textFormat: Text.PlainText
      text: root.glyph
      color: root.muted
      font.family: root.fontFamily
      font.pixelSize: Style.font.display
    }

    PlainLabel {
      objectName: "emptySentence"
      width: parent.width
      wrapMode: Text.WordWrap
      elide: Text.ElideNone
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.body
      text: root.sentence
    }

    PlainLabel {
      objectName: "emptyDetail"
      visible: root.detail !== ""
      width: parent.width
      wrapMode: Text.WordWrap
      elide: Text.ElideNone
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.caption
      text: root.detail
    }

    // The buttons side by side; the second wraps under the first where both don't fit.
    // Each is named by its words and described by its tooltip, which names its key. A
    // button never wider than the state: the kit's Button fits its words to a narrower
    // width (zoomed text at 400 px).
    Flow {
      objectName: "emptyButtons"
      visible: root.actionText !== ""
      width: parent.width
      spacing: Style.spacing.md

      Button {
        objectName: "emptyAction"
        width: Math.min(implicitWidth, parent.width)
        text: root.actionText
        tooltipText: root.actionTooltip
        bordered: true
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.bodySmall
        Accessible.role: Accessible.Button
        Accessible.name: root.actionText
        Accessible.description: root.actionTooltip
        onClicked: root.action()
      }

      Button {
        objectName: "emptySecond"
        visible: root.secondText !== ""
        width: Math.min(implicitWidth, parent.width)
        text: root.secondText
        tooltipText: root.secondTooltip
        bordered: true
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.bodySmall
        Accessible.role: Accessible.Button
        Accessible.name: root.secondText
        Accessible.description: root.secondTooltip
        onClicked: root.second()
      }
    }
  }
}
