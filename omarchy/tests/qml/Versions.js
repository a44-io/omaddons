.pragma library

// The omaddons version the QML tests' envelopes carry: their own, and the binary's,
// which qml_fixtures.js restamps with it so a render reads the same at every release.
// Any version is the widget's (omad-widget-plugin-3bcbh.4): it reads every contract from
// its manifest's minimum, and has no Build.js to compare a version with.

var TOOL_VERSION = "0.0.0-fixture"

// The contract the QML tests' own envelopes carry: the binary's, which is the widget's
// minimum (Model.CONTRACT_MIN; model.test.js holds the two equal), so a raise of the
// minimum changes this line, not every test's envelope.
var CONTRACT = "1.3"
