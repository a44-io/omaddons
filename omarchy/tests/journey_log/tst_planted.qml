import QtQuick
import QtQuick.Controls as QQC
import QtTest
import "../qml/JourneyLog.js" as JourneyLog

// The journey log's planted subject (omad-8c50i.68), run only by selftest.js beside it,
// through the same qmltestrunner flags and the same demultiplexer as the suite. It lives
// outside tests/qml/ because qmltestrunner runs every subdirectory of its -input, and the
// suite must never run a test planted to fail.
//
// Its frame is a small fake: a settings sheet with a visible text and a password field
// named githubToken. Its registry is a fake ProcessRegistry. Its token has a GitHub
// token's shape, 40 characters, built at run time so that no token-shaped literal is in
// the tree; selftest.js builds the same one.
TestCase {
  id: testCase
  name: "Planted"
  when: windowShown
  visible: true
  width: 400
  height: 300

  property var log: null
  readonly property string token: "gh" + "p_" + "Pl4nted0".repeat(4) + "Tok3"

  // ProcessRegistry's shape: launches appended with concat, as the stub does.
  QtObject {
    id: registry
    property var launches: []
    property var detached: []
  }

  QtObject {
    id: fakeProcess
    property string written: ""
    property bool stdinClosed: false
  }

  // PanelView's names, as JourneyLog.js reads them: a view, a phase and an open settings
  // sheet.
  Item {
    id: frame
    objectName: "frame"
    anchors.fill: parent
    property string view: "settings"
    property string phase: "ok"
    property bool settingsOpen: true
    property int rowCount: 0
    property int cursor: 0
    property bool cursorActive: false

    Column {
      objectName: "settings"
      property string title: "Settings"
      spacing: 4

      Text { text: "GitHub token" }

      QQC.TextField {
        id: tokenField
        objectName: "githubToken"
        width: 300
        echoMode: TextInput.Password
      }

      Text { text: "A token stays on this machine." }
    }
  }

  function journal(name) {
    log = JourneyLog.open(testCase, { "journey": name, "width": 400, "mouse": false, "zoom": 1, "registry": registry,
      "home": "/home/fixture", "window": testCase.Window.window, "frame": function() { return frame } })
  }

  function cleanup() {
    if (log) log.close()
    log = null
    registry.launches = []
    fakeProcess.written = ""
    fakeProcess.stdinClosed = false
    tokenField.text = ""
  }

  // The token typed unregistered into a field whose name says token (the name rule), shown
  // hidden (the hidden-field rule), carried by a launch in its environment and on its
  // standard input; then a failing compare of the field's text, through QtTest's compare,
  // so qmltestrunner's Actual line holds the token and only the backstop removes it.
  function test_planted_failing_step() {
    journal("a planted token")
    log.step("the token typed")
    tokenField.forceActiveFocus()
    log.input("type", "githubToken", token)
    tokenField.text = token
    log.sees("the token, typed")
    registry.launches = registry.launches.concat([{ "process": fakeProcess, "command": ["omaddons", "--json", "sync", "-",
      "/home/fixture/Games"], "environment": { "GITHUB_TOKEN": token, "LANG": "C" }, "stdinEnabled": true }])
    fakeProcess.written = token + "\n"
    fakeProcess.stdinClosed = true
    log.note("the launch read the token on its standard input")
    log.step("the planted failing step")
    log.compare(tokenField.text, "another value", "the field holds another value")
  }

  // The token registered first: the failing compare goes through verify, so no line of
  // qmltestrunner's holds it.
  function test_a_secret_never_reaches_the_runner_output() {
    journal("a registered token")
    log.secret(token)
    log.step("a value holding the registered token")
    log.compare("token=" + token, "token=none", "the value holds no token")
  }

  function test_a_passing_subject() {
    journal("a passing journey")
    log.step("the only step")
    log.input("key", "Return")
    log.sees("the settings")
    log.verify(true, "it holds")
  }

  // More messages than qmltestrunner's default budget of 2,000.
  function test_more_records_than_the_budget() {
    journal("more records than the budget")
    log.step("2,500 notes")
    for (var i = 0; i < 2500; i++) log.note("note " + (i + 1))
  }

  // Five records, then a wait the self-test cuts short with SIGKILL.
  function test_killed() {
    journal("killed")
    log.step("waiting to be killed")
    log.note("one")
    log.note("two")
    log.note("three")
    wait(60000)
  }
}
