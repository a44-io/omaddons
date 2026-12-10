// The bar widget's words (design doc §6.2): COPY, the ids every view names its words
// by; ERROR_WORDS and WARNING_WORDS, the words of each code `omaddons robot-docs errors`
// lists; and copy(), the one formatter.
//
// The lowest of the model's four files (Model.js says how they fit): it imports
// nothing, and Shared.js names each of these again, so every file above it reads `copy`
// and `COPY` as one file did before (omad-widget-plugin-3bcbh.1). The words guard
// (tests/copy_guard.js) reads the tables here.
//
// No `.pragma`: each importer gets its own copy. Engine-neutral JavaScript only (no QML
// globals, ES2017 at most, `var`/`function`), so Qt's V4 and bun behave alike. bun loads
// it through tests/load.js, which gives its top-level names as QML's `.import` does.

// The widget's words (design doc §6.2): ids to templates with named {slots}, and a
// {one, other} pair chosen by the `n` slot. copy() is the one formatter. The plan
// sheet's words start the table; the other views move theirs here as they are rebuilt.
var COPY = {
  "sheet.cancel": "Cancel",
  // A sheet's confirm button when its caller names none.
  "sheet.confirm.default": "Confirm",
  "sheet.date.unknown": "an earlier time",
  "sheet.title.generic": "Go ahead with this change?",
  "sheet.confirm.generic": "Continue",
  "sheet.title.failed": "omaddons couldn't say what this would do",

  "sheet.title.update.one": "Update {addon} on {client}?",
  "sheet.title.update.client": "Update {n} addons on {client}?",
  "sheet.title.update.clients": "Update {n} addons on {m} clients?",
  "sheet.confirm.update.one": "Update {addon}",
  "sheet.confirm.update.many": "Update {n}",
  "sheet.title.install.one": "Install {addon} on {client}?",
  "sheet.title.install.client": "Install {n} addons on {client}?",
  "sheet.title.install.clients": "Install {n} addons on {m} clients?",
  "sheet.confirm.install.one": "Install {addon}",
  "sheet.confirm.install.many": "Install {n}",
  // An install on several clients (omad-3rre).
  "sheet.title.install.each": "Install {addon} on {clients}?",
  "sheet.confirm.install.each": { "one": "Install on 1 client", "other": "Install on {n} clients" },
  "sheet.each.effect": "{client}: {text}",
  "each.result.installed": "Installed {addon} on {clients}",
  "each.result.failed": "{client} failed: {why}",
  "each.result.not_run": "not run on {clients}",
  "each.result.none": "Installed {addon} nowhere",
  "each.result.undo": "Undo takes back {owner} install; History has each",
  "each.skipped": "{client}: {why}",
  "each.nothing": "{addon} is already installed",
  "each.stale": "changed since you looked, so it is shown again",
  "search.chooser.every": { "one": "Every client it works on (1)", "other": "Every client it works on ({n})" },
  "sheet.title.reinstall.one": "Repair {addon} on {client}?",
  "sheet.title.reinstall.client": "Repair {n} addons on {client}?",
  "sheet.title.reinstall.clients": "Repair {n} addons on {m} clients?",
  "sheet.confirm.reinstall.one": "Repair {addon}",
  "sheet.confirm.reinstall.many": "Repair {n}",
  "sheet.title.remove.one": "Remove {addon} from {client}?",
  "sheet.title.remove.client": "Remove {n} addons from {client}?",
  "sheet.title.remove.clients": "Remove {n} addons from {m} clients?",
  "sheet.confirm.remove.one": "Remove {addon}",
  "sheet.confirm.remove.many": "Remove {n}",
  "sheet.title.adopt.one": "Take over {addon} on {client}?",
  "sheet.title.adopt.client": "Take over {n} addons on {client}?",
  "sheet.title.adopt.clients": "Take over {n} addons on {m} clients?",
  "sheet.confirm.adopt.one": "Take over {addon}",
  "sheet.confirm.adopt.many": "Take over {n}",
  "sheet.title.pin.one": "Pin {addon} on {client}?",
  "sheet.title.pin.client": "Pin {n} addons on {client}?",
  "sheet.title.pin.clients": "Pin {n} addons on {m} clients?",
  "sheet.confirm.pin.one": "Pin {addon}",
  "sheet.confirm.pin.many": "Pin {n}",
  "sheet.title.unpin.one": "Unpin {addon} on {client}?",
  "sheet.title.unpin.client": "Unpin {n} addons on {client}?",
  "sheet.title.unpin.clients": "Unpin {n} addons on {m} clients?",
  "sheet.confirm.unpin.one": "Unpin {addon}",
  "sheet.confirm.unpin.many": "Unpin {n}",
  "sheet.title.skip.one": "Skip this release of {addon} on {client}?",
  "sheet.title.skip.client": "Skip {n} releases on {client}?",
  "sheet.title.skip.clients": "Skip {n} releases on {m} clients?",
  "sheet.confirm.skip.one": "Skip it",
  "sheet.confirm.skip.many": "Skip {n}",
  "sheet.title.unskip.one": "Offer {addon}'s skipped release again on {client}?",
  "sheet.title.unskip.client": "Offer {n} skipped releases again on {client}?",
  "sheet.title.unskip.clients": "Offer {n} skipped releases again on {m} clients?",
  "sheet.confirm.unskip.one": "Offer again",
  "sheet.confirm.unskip.many": "Offer {n} again",
  "sheet.title.change.one": "Change {addon} on {client}?",
  "sheet.title.change.client": "Make {n} changes on {client}?",
  "sheet.title.change.clients": "Make {n} changes on {m} clients?",
  "sheet.confirm.change.one": "Change {addon}",
  "sheet.confirm.change.many": "Change {n}",

  "sheet.item.install": "{version} (new)",
  "sheet.item.remove": { "one": "{version} (1 folder)", "other": "{version} ({n} folders)" },
  "sheet.item.edit": "changes its {fields}",
  "sheet.item.skip": "{versions} (skipped)",
  // A rollback (`skip --back`, RG-61).
  "sheet.item.rollback": "goes back to {to}: the files that were installed before",
  "sheet.item.rollback.skipped": "; {versions} is skipped",
  "sheet.title.rollback.one": "Take {addon} back on {client}?",
  "sheet.title.rollback.client": "Take {n} addons back on {client}?",
  "sheet.title.rollback.clients": "Take {n} addons back on {m} clients?",
  "sheet.confirm.rollback.one": "Go back",
  "sheet.confirm.rollback.many": "Go back",
  "sheet.item.unskip": "{versions} (offered again)",
  // The lead of every sheet but an undo's (sheet.undo.lead.*, whose words some of these
  // share), omad-8c50i.88: what clicking does and where, in the present tense. One item
  // names its addon with its version, and its client; several name up to three of each, or
  // count them.
  "sheet.lead.update": "This updates {addon} on {client} from {now} to {then}.",
  "sheet.lead.update.unversioned": "This updates {addon} on {client}.",
  "sheet.lead.update.several": "This updates {addons} on {clients}.",
  "sheet.lead.install": "This installs {addon} on {client}.",
  "sheet.lead.install.several": "This installs {addons} on {clients}.",
  "sheet.lead.reinstall": "This puts {owner} files on {client} back exactly as released.",
  "sheet.lead.reinstall.several": "This puts the files of {addons} on {clients} back exactly as released.",
  "sheet.lead.remove": {
    "one": "This removes {addon} and its folder from {client}. Undo brings it back.",
    "other": "This removes {addon} and its {n} folders from {client}. Undo brings them back."
  },
  "sheet.lead.remove.uncounted": "This removes {addon} from {client}. Undo brings it back.",
  "sheet.lead.remove.several": "This removes {addons} and their folders from {clients}. Undo brings them back.",
  "sheet.lead.adopt": "omaddons starts managing {addon} on {client}. Nothing is reinstalled or moved, and Undo reverts it.",
  "sheet.lead.adopt.several": "omaddons starts managing {addons} on {clients}. Nothing is reinstalled or moved, and Undo reverts it.",
  "sheet.lead.pin": "This pins {addon} on {client}, so updates pass it over.",
  "sheet.lead.pin.several": {
    "one": "This pins {addons} on {clients}, so updates pass it over.",
    "other": "This pins {addons} on {clients}, so updates pass them over."
  },
  "sheet.lead.skip": "This skips {addon} on {client}, so updates pass it over.",
  "sheet.lead.skip.several": "This skips a release of {addons} on {clients}, so updates pass it over.",
  "sheet.lead.rollback": "This takes {addon} on {client} from {now} back to {then}, with the files that were installed before.",
  "sheet.lead.rollback.skips": "Updates then pass over {versions}.",
  "sheet.lead.rollback.several": "This takes {addons} on {clients} back to the files that were installed before.",
  "sheet.lead.change": "This changes {addon} on {client}.",
  "sheet.lead.change.several": "This changes {addons} on {clients}.",
  "sheet.lead.restore": "This puts all of {owner} settings back from the backup of {date}. Undo brings today's back.",
  "sheet.lead.restore_addon": "This puts {owner} settings on {client} back from the backup of {date}. Undo brings today's back.",
  "sheet.lead.clear_addon": "This backup has none of {owner} settings, so they go back to the addon's defaults on {client}. Undo brings them back.",
  "sheet.lead.prune": "This deletes a backup on {client} ({backup}), and can't be undone.",
  "sheet.lead.prune.several": "This deletes {n} backups on {clients}, and can't be undone.",
  "sheet.lead.forget": "This takes {client} off omaddons' list of clients. Nothing in its folder is touched.",
  "sheet.lead.repair": { "one": "This makes the change below to repair it.", "other": "This makes the {n} changes below to repair it." },
  "sheet.lead.repair.finish": "This finishes an interrupted change to repair it.",
  "sheet.lead.repair.undo": "Undo last reverts it.",

  // An undo's sheet (omad-8c50i.65): the question names what is undone, from History's
  // record of the change ({what}, `undo.what.*`), and no date. Without History's line it
  // names the change and its clients (the fallback).
  "sheet.title.undo": "Undo {what}?",
  "sheet.title.redo": "Redo {what}?",
  "sheet.title.undo.fallback": "Undo the {change} on {clients}?",
  "sheet.title.undo.nowhere": "Undo the {change}?",
  "sheet.title.redo.fallback": "Redo the change on {clients}?",
  "sheet.title.redo.fallback.nowhere": "Redo the change?",
  // What a change did, as the undo's question and History's undo name it.
  "undo.what.install": { "one": "installing {addon}", "other": "installing {n} addons" },
  "undo.what.update": { "one": "updating {addon}", "other": "updating {n} addons" },
  "undo.what.reinstall": { "one": "repairing {owner} files", "other": "repairing the files of {n} addons" },
  "undo.what.remove": { "one": "removing {addon}", "other": "removing {n} addons" },
  "undo.what.adopt": { "one": "taking over {addon}", "other": "taking over {n} addons" },
  "undo.what.pin": { "one": "pinning {addon}", "other": "pinning {n} addons" },
  "undo.what.unpin": { "one": "unpinning {addon}", "other": "unpinning {n} addons" },
  "undo.what.skip": { "one": "skipping a release of {addon}", "other": "skipping releases of {n} addons" },
  "undo.what.unskip": { "one": "offering a release of {addon} again", "other": "offering releases of {n} addons again" },
  "undo.what.skip.mixed": "changing the skipped releases",
  "undo.what.sync": "matching your addon list",
  "undo.what.restore": { "one": "restoring {owner} settings", "other": "restoring the settings of {n} addons" },
  "undo.what.restore.whole": "restoring the settings",
  "undo.what.repair": "the repair",
  "undo.what.none": "the {change}",
  // The "before …" the leads end with.
  "sheet.undo.before": "before the {change}",
  "sheet.undo.before.sync": "before you matched your addon list",
  "sheet.undo.before.repair": "before the repair",
  "sheet.undo.before.redo": "before the undo",
  "sheet.undo.before.again": "before the redo",
  // The lead: what clicking does, in plain words. One item names its addon (with its
  // version, when known), its client; several name up to three of each, or count them.
  "sheet.undo.lead.remove": "This removes {addon} from {client}.",
  "sheet.undo.lead.remove.several": "This removes {addons} from {clients}.",
  "sheet.undo.lead.put_back": "This puts {addon} back on {client}.",
  "sheet.undo.lead.put_back.several": "This puts {addons} back on {clients}.",
  "sheet.undo.lead.back": "This takes {addon} on {client} from {now} back to {then}.",
  "sheet.undo.lead.back.several": {
    "one": "This takes {addons} on {clients} back to the version it had {before}.",
    "other": "This takes {addons} on {clients} back to the versions they had {before}."
  },
  "sheet.undo.lead.unmanage": "omaddons stops managing {addon} on {client}. Its folders stay as they are.",
  "sheet.undo.lead.unmanage.several": {
    "one": "omaddons stops managing {addons} on {clients}. Its folders stay as they are.",
    "other": "omaddons stops managing {addons} on {clients}. Their folders stay as they are."
  },
  "sheet.undo.lead.manage": "omaddons manages {addon} on {client} again. Its folders stay as they are.",
  "sheet.undo.lead.manage.several": {
    "one": "omaddons manages {addons} on {clients} again. Its folders stay as they are.",
    "other": "omaddons manages {addons} on {clients} again. Their folders stay as they are."
  },
  "sheet.undo.lead.unpin": "This unpins {addon} on {client}, so updates reach it again.",
  "sheet.undo.lead.unpin.several": {
    "one": "This unpins {addons} on {clients}, so updates reach it again.",
    "other": "This unpins {addons} on {clients}, so updates reach them again."
  },
  "sheet.undo.lead.pin": "This pins {addon} on {client} at {version} again.",
  "sheet.undo.lead.pin.unversioned": "This pins {addon} on {client} again.",
  "sheet.undo.lead.pin.several": "This pins {addons} on {clients} again.",
  "sheet.undo.lead.unskip": "This offers {addon} on {client} again.",
  "sheet.undo.lead.unskip.several": "This offers the skipped releases of {addons} on {clients} again.",
  "sheet.undo.lead.skip": "This skips {addon} on {client} again.",
  "sheet.undo.lead.skip.several": "This skips those releases of {addons} on {clients} again.",
  "sheet.undo.lead.files": "This puts {owner} files on {client} back as they were {before}.",
  "sheet.undo.lead.files.several": "This puts the files of {addons} on {clients} back as they were {before}.",
  "sheet.undo.lead.settings": "This puts {owner} settings on {client} back as they were {before}.",
  "sheet.undo.lead.settings.whole": "This puts every setting on {client} back as it was {before}.",
  "sheet.undo.lead.settings.several": "This puts the settings of {addons} on {clients} back as they were {before}.",
  "sheet.undo.lead.as_was": "This puts {addon} on {client} back as it was {before}.",
  "sheet.undo.lead.as_was.several": {
    "one": "This puts {addons} on {clients} back as it was {before}.",
    "other": "This puts {addons} on {clients} back as they were {before}."
  },
  "sheet.undo.lead.mixed": {
    "one": "This puts {addons} on {clients} back as it was {before}:",
    "other": "This puts {addons} on {clients} back as they were {before}:"
  },
  "sheet.undo.lead.fallback": {
    "one": "This puts {clients} back as it was {before}.",
    "other": "This puts {clients} back as they were {before}."
  },
  "sheet.undo.lead.repair": "This reverses what the repair changed.",
  "sheet.undo.lead.repair.redo": "This makes the repair's changes again.",
  // A mixed undo's addons, under what happens to each.
  "sheet.undo.group.remove": "Removes",
  "sheet.undo.group.put_back": "Puts back",
  "sheet.undo.group.back": "Takes back",
  "sheet.undo.group.unmanage": "Stops managing",
  "sheet.undo.group.manage": "Manages again",
  "sheet.undo.group.unpin": "Unpins",
  "sheet.undo.group.pin": "Pins again",
  "sheet.undo.group.unskip": "Offers again",
  "sheet.undo.group.skip": "Skips again",
  "sheet.undo.group.files": "Puts back files",
  "sheet.undo.group.settings": "Puts back settings",
  "sheet.undo.group.as_was": "Puts back as it was",
  // The fallback's lines: one sentence per folder.
  "sheet.undo.item.folder_removed": "Removes the folder {folder}.",
  "sheet.undo.item.folder_restored": "Puts back the folder {folder} as it was.",
  // The button: what happens, when every addon has one effect.
  "sheet.undo.confirm.remove": { "one": "Remove {addon}", "other": "Remove {n} addons" },
  "sheet.undo.confirm.put_back": { "one": "Put back {addon}", "other": "Put back {n} addons" },
  "sheet.undo.confirm.back": { "one": "Take {addon} back to {then}", "other": "Take {n} addons back" },
  "sheet.undo.confirm.unmanage": { "one": "Stop managing {addon}", "other": "Stop managing {n} addons" },
  "sheet.undo.confirm.files": "Undo the repair",
  "sheet.undo.confirm.change": "Undo the {change}",
  "sheet.undo.confirm.redo": "Redo the {change}",
  // What else the undo does that could change the player's mind.
  "sheet.undo.played": {
    "one": "Also puts {owner} settings back as they were {before}: {n} file the game changed since (undo data keeps it).",
    "other": "Also puts {owner} settings back as they were {before}: {n} files the game changed since (undo data keeps them)."
  },
  "sheet.undo.played.uncounted": "Also puts these addons' settings back as they were {before}, where the game changed them since (undo data keeps them).",
  "sheet.undo.owner.several": "these addons'",
  "sheet.undo.deferred": "Addon settings stay as they are, because the game is running. Quit it first to put them back too.",
  "sheet.undo.out_of_scope": "Settings in a synced folder omaddons doesn't touch stay as they are.",
  "sheet.undo.skips": {
    "one": "Updates, automatic ones too, then pass over {releases} until a newer release comes out, or until you choose Offer again on its row in Updates.",
    "other": "Updates, automatic ones too, then pass over {releases} until a newer release comes out, or until you choose Offer again on their rows in Updates."
  },
  "sheet.undo.unskips": "Updates offer {releases} again.",
  "sheet.undo.unmanaged_back": {
    "one": "Also puts back the folder {folders}, which was there before the install.",
    "other": "Also puts back the folders {folders}, which were there before the install."
  },
  // Details: every effect the CLI's approval names, and what the preview says it moves,
  // each as what the click will do.
  "sheet.effect.folders_removed.undo": "Removes the folder {folder}. Redo, in History, puts it back.",
  "sheet.effect.folders_removed.redo": "Removes the folder {folder}. Undo, in History, puts it back.",
  // The approval's `destructive`, which on an undo means it undoes a change (README's
  // approval summary).
  "sheet.effect.destructive.undo": "Undoes the change. Redo, in History, makes it again.",
  "sheet.effect.destructive.redo": "Makes the change again. Undo, in History, undoes it again.",
  "sheet.detail.folder_restored": "Puts back the folder {folder} as it was.",
  "sheet.detail.sv_restored": {
    "one": "Puts back {n} addon settings file the game changed since (undo data keeps the current one).",
    "other": "Puts back {n} addon settings files the game changed since (undo data keeps the current ones)."
  },
  "sheet.detail.sv_deferred": {
    "one": "Leaves {n} addon settings file as it is, because the game is running.",
    "other": "Leaves {n} addon settings files as they are, because the game is running."
  },
  "sheet.detail.sv_out_of_scope": "Leaves settings in a synced folder as they are.",
  "sheet.detail.skip_marked": "Updates then pass over {release}.",
  "sheet.detail.skip_cleared": "Updates offer {release} again.",
  "sheet.detail.on_client": "On {client}: its part of the change.",
  "sheet.change.install": "install",
  "sheet.change.update": "update",
  "sheet.change.remove": "removal",
  "sheet.change.undo": "undo",
  "sheet.change.restore": "restore",
  "sheet.change.repair": "repair",
  // The other undoable kinds (omad-8c50i.22): a take-over, a pasted addon list applied
  // (`sync`), pins and skipped releases. Shared.changeWord reads these for the undo
  // sheet, History's "Undid the …" and the Undo button.
  "sheet.change.adopt": "take-over",
  "sheet.change.sync": "addon list",
  "sheet.change.pin": "pin",
  "sheet.change.skip": "skip",
  "sheet.change.other": "change",

  "sheet.title.restore": "Restore all of {owner} settings from {date}?",
  "sheet.confirm.restore": "Restore all settings",
  "sheet.title.restore_addon": "Restore {owner} settings on {client} from {date}?",
  "sheet.confirm.restore_addon": "Restore {owner} settings",
  // One addon's restore that puts nothing back and moves its files aside (omad-8c50i.62).
  "sheet.title.clear_addon": "Clear {owner} settings on {client}?",
  "sheet.confirm.clear_addon": "Clear {owner} settings",
  "sheet.item.restore": "{files} back, {differed} differ now, {created} added since (moved aside)",
  "sheet.item.restore_addon": "{replaced} replaced, {restored} back, {created} added since (moved aside)",

  "sheet.title.prune.one": "Delete a backup on {client}?",
  "sheet.title.prune.client": "Delete {n} backups on {client}?",
  "sheet.title.prune.clients": "Delete {n} backups on {m} clients?",
  "sheet.confirm.prune.one": "Delete",
  "sheet.confirm.prune.many": "Delete {n}",
  "sheet.item.prune": "{kind}, {size}",
  "backup.kind.manual": "made by you",
  "backup.kind.auto": "automatic",
  "backup.kind.before_restore": "before a restore",
  "backup.kind.imported": "imported",
  "backup.kind.recovered": "rescued from an interrupted restore",
  "backup.kind.auto.pre_change": "automatic, before a change",
  "backup.kind.auto.post_session": "automatic, after play",
  "backup.kind.short.pre_change": "before a change",
  "backup.kind.short.post_session": "after play",
  "backup.proof.capture": "checked when made",
  "backup.proof.import": "checked when imported",
  "backup.proof.later": "checked since",
  "backup.proof.verified": "checked",

  // The Backups view (1n2p.29, design doc §2.3, §6.3, §7).
  // Sentences, never "Label: value" (omad-8c50i.12: colons read as machine-written). The
  // view says once what every client in scope shares, and in every state what a backup
  // saves (omad-8c50i.40: a client's whole WTF/, never its addon settings alone); the free
  // space shows only where it is the reason.
  "backups.auto.on": "Automatic backups are on.",
  "backups.auto.on.what": "Before the day's first change and after you play, omaddons saves your game options, keybindings, macros, chat and every addon's settings.",
  "backups.what": "A backup saves your game options, keybindings, macros, chat and every addon's settings.",
  // A client never started has no settings folder, so nothing to back up: no Back up,
  // and `b` says so (omad-8c50i.40).
  "backups.nothing_yet": "Nothing to back up yet. {client} makes its settings the first time it starts.",
  "backups.nothing_now": "Nothing to back up now. {client} makes its settings again when it starts.",
  "backups.nothing_anywhere": "No client has settings to back up yet.",
  "backups.auto.off": "Automatic backups are off.",
  "backups.auto.space_low": "Automatic backups are paused because only {free} is free.",
  "backups.auto.space_low.unknown": "Automatic backups are paused because the drive is low on space.",
  // Settings' "Daily, full copies where needed" (daily-copy) is the full copies.
  "backups.auto.no_reflink": "This drive can't make free copies, so automatic backups are skipped. Back up by hand, or choose full copies in Settings.",
  "backups.auto.failed": "The last automatic backup failed.",
  "backups.count": { "one": "1 backup", "other": "{n} backups" },
  "backups.newest": "newest {when}",
  "backups.shown": "{shown} of {total} shown",
  "backups.unreadable": "The backups folder can't be read, so its backups weren't listed.",
  "backups.undo": { "one": "Undo data for 1 change", "other": "Undo data for {n} changes" },
  "backups.undo.size": "{size}",
  "backups.undo.at_least": "at least {size}",
  "backups.undo.due": { "one": "1 due for cleanup", "other": "{n} due for cleanup" },
  "backups.back_up": "Back up",
  "backups.clean_up": "Clean up undo data",
  "backups.clean_up.tip": "Its repair is in Issues, and it says what it deletes before it runs",
  "backups.when.unknown": "date unknown",
  "backups.reason": "“{reason}”",
  "backups.writing": "taken while the game was writing",
  "backups.chip.busy": "in use",
  "backups.chip.damaged": "damaged",
  "backups.chip.unrestorable": "can't be restored",
  "backups.action.restore": "Restore settings",
  "backups.action.delete": "Delete",
  "backups.delete.label": "Delete {owner} backup from {at}",
  "backups.busy": "This backup is in use. Try again when it's free.",
  "backups.page.held": "Addon settings in it",
  "backups.page.reading": "Reading which addons' settings it holds…",
  "backups.page.failed": "Couldn't read which addons' settings it holds.",
  "backups.page.gone": "This backup is gone.",
  "backups.page.restore_one": "Restore its settings",

  // The settings sheet (1n2p.31, design doc §2.7).
  "settings.title": "Settings",
  "settings.keys": "j/k to move · Enter or l to change, h back · Esc to close",
  // A typed row's box, in the row it edits (omad-8c50i.41): the foot line while it is
  // open, and the button beside it that does what Enter does.
  "settings.edit.keys": "Enter to save · Esc keeps the one before",
  // The box that adds a client (omad-8c50i.55): nothing was there before to keep.
  "settings.edit.keys.add": "Enter to add · Esc closes the box",
  "settings.edit.keys.add.browse": "Enter to add · Ctrl+O to browse · Esc closes the box",
  "settings.edit.save": "Save",
  "settings.edit.save.named": "Save {label}",
  "settings.section.panel": "Panel",
  "settings.panel.panelWidth": "Width",
  // `z` fills the screen whatever the width: it is the key table's, not this row's
  // (omad-8c50i.93).
  "settings.panel.panelWidth.about": "How wide the panel opens, from 400 to 800 px.",
  "settings.panel.refreshIntervalSec": "Refresh when nothing changed",
  "settings.panel.refreshIntervalSec.about": "omaddons tells the panel about every change, so this is only a safety net. Every 15 s while the panel is open.",
  "settings.panel.autoCheck": "Check for updates when due",
  "settings.panel.autoCheck.about": "In the background, when a client's last check is older than omaddons' check interval.",
  "settings.panel.autoUpdate": "Update addons by themselves",
  "settings.panel.autoUpdate.about": "After a background check, while no game runs, routine updates install by themselves and a notification offers Undo. Anything else waits for you.",
  "settings.panel.autoUpdate.stopped": "Turned off after an automatic update failed. On tries again after the next check.",
  "settings.panel.notifyErrors": "Notify about Lua errors after a session",
  "settings.panel.notifyErrors.about": "Once you quit, if the session left new Lua errors.",
  "settings.panel.notifyUpdates": "Notify about new updates",
  "settings.panel.notifyUpdates.about": "When a check finds updates that weren't there before.",
  "settings.panel.notifyWhilePlaying": "Notify while a game runs",
  "settings.panel.notifyWhilePlaying.about": "Off holds them while a game runs, and says what came up in one notification when it stops.",
  "settings.panel.binary": "omaddons binary",
  "settings.panel.binary.about": "Empty runs the omaddons on your PATH. A full path runs another build.",
  "settings.panel.binary.edit": "Type a full path, then Enter. Esc keeps the one before.",
  "settings.panel.binary.invalid": "A full path starts with /. Empty runs the one on your PATH.",
  // The binary's check once saved (omad-8c50i.54), said in its row.
  "settings.panel.binary.checking": "Checking that omaddons starts…",
  "settings.panel.binary.ok": "Found omaddons {version} there",
  "settings.panel.binary.ok_path": "Found omaddons {version} on your PATH",
  "settings.panel.binary.missing": "Nothing starts at {path}. Check the path, or empty it to use the omaddons on your PATH.",
  "settings.panel.binary.missing_path": "Can't find omaddons on your PATH.",
  // How a change from the sheet goes, said in the row that ran it (omad-8c50i.54).
  "settings.outcome.saving": "Saving…",
  "settings.outcome.busy": "Another change is running. Try this again when it ends.",
  "settings.value.on": "On",
  "settings.value.off": "Off",
  "settings.value.px": "{n} px",
  "settings.value.seconds": "{n} s",
  "settings.value.minutes": "{n} min",
  "settings.value.minutes_seconds": "{n} min {s} s",
  "settings.value.binary_found": "the one on your PATH",
  "settings.value.hours": "{n} h",
  "settings.section.omaddons": "omaddons",
  "settings.omaddons.reading": "Reading omaddons' settings…",
  "settings.omaddons.failed": "Couldn't read omaddons' settings.",
  "settings.omaddons.change": "{setting}: {value}",
  "settings.result": "{setting}: {value}",
  "settings.result.unchanged": "{setting}: already {value}",
  "settings.result.name": "Renamed it {value}",
  "settings.result.name.builtin": "Its built-in name is back",
  "settings.result.family": "Its game: {value}",
  "settings.result.default": "Default client: {client}",
  "settings.section.clients": "Clients",
  "settings.clients.default_mark": "default",
  "settings.clients.name.about": "Enter renames it: the panel and status show this name, and empty brings back the built-in one. Its id stays {id}.",
  "settings.clients.name.label": "Rename {client}",
  "settings.clients.name.edit": "Type its name, then Enter. Empty brings back the built-in name, and Esc keeps this one.",
  "settings.clients.name.placeholder": "the built-in name",
  "settings.clients.name.invalid": "One line, at most 200 characters.",
  "settings.clients.family": "{owner} game",
  "settings.clients.family.about": "omaddons can't read this client's version. Its game decides which addon builds it takes.",
  "settings.clients.family.unknown": "not known",
  "settings.clients.default": "Default client",
  "settings.clients.default.about": "Where an install goes when you don't choose a client. default_target in config.toml wins over it.",
  "settings.clients.default.none": "none",
  "settings.clients.missing": "{client} · not found",
  "settings.clients.forget": "Forget",
  "settings.clients.forget.label": "Forget {client}",
  "settings.clients.forget.about": "It's no longer installed. Enter forgets it, after showing what that does.",
  "settings.clients.forget.none": "It's no longer installed. Issues says what can be done about it.",
  "settings.clients.rescan": "Scan for clients",
  "settings.clients.rescan.about": "Looks for World of Warcraft clients again: new ones, and ones that moved.",
  "settings.clients.rescan.running": "Looking for clients…",
  "settings.clients.rescan.found": "Found {clients}",
  "settings.clients.rescan.back": "Found {clients} again",
  "settings.clients.rescan.none": "No new clients found",
  "settings.clients.rescan.failed": "The scan for clients didn't work",
  "settings.clients.forget.running": "Forgetting {client}…",
  "settings.clients.add": "Add a client by its folder",
  "settings.clients.add.about": "For a client omaddons doesn't find by itself, such as a private server's.",
  // Under its box, typed in the row (omad-8c50i.55): the page's sentence with no colon,
  // as the sheet's other instructions have none (omad-8c50i.41).
  "settings.clients.add.edit": "The game's folder, with Wow.exe (or WowClassic.exe) and its Interface folder in it, or the one above _retail_ and _classic_. Type it from / or ~/, then Enter.",
  // The GitHub section (omad-r0to).
  "settings.section.github": "GitHub",
  // The token's state as a row's value (omad-8c50i.54), never the token.
  "settings.github.state": "GitHub token",
  "settings.github.state.none": "none",
  "settings.github.state.none.about": "Without one, GitHub allows 60 requests an hour, enough for a few dozen addons from GitHub. A token raises it to 5,000. Most players never need one.",
  "settings.github.state.file": "saved",
  "settings.github.state.file.about": "omaddons saved it and sends it only to api.github.com. With it, GitHub allows 5,000 requests an hour.",
  "settings.github.state.env": "from OMADDONS_GITHUB_TOKEN",
  "settings.github.state.env.about": "The environment's token comes first: change it where it is set.",
  "settings.github.state.config": "from config.toml",
  "settings.github.state.config.about": "config.toml names where the token comes from: change it there.",
  "settings.github.state.config_unreadable": "can't be read",
  "settings.github.state.config_unreadable.about": "Its credential isn't there: GitHub is asked without a token until it is.",
  "settings.github.from_gh": "Use the gh login",
  "settings.github.from_gh.about": "If you use GitHub's gh tool, saves the token it's logged in with. omaddons asks gh only when you choose this.",
  "settings.github.from_gh.label": "Use the gh login for GitHub",
  "settings.github.from_gh.running": "Asking gh for its token…",
  "settings.github.set": "Set a token in a terminal",
  "settings.github.set.about": "Copies the command: the token goes on standard input, never through the panel.",
  "settings.github.set.copied": "Copied: run it in a terminal",
  "settings.github.clear": "Forget the token",
  "settings.github.clear.about": "Deletes the stored token. GitHub is then asked without one.",
  "settings.github.clear.label": "Forget the GitHub token",
  "settings.github.clear.running": "Forgetting the token…",
  "settings.github.result.stored": "GitHub token stored from the gh login",
  "settings.github.result.cleared": "GitHub token forgotten",
  // The sheet's last line (omad-r0to): everything else lives in config.toml.
  "settings.section.other": "Everything else",
  "settings.other.config": "Open config.toml",
  "settings.other.config.about": "Every other setting is in {path}, opened in your editor.",
  "settings.other.config_failed": "Couldn't open config.toml (omarchy-launch-editor is missing)",
  "settings.family.mainline": "Retail",
  "settings.family.vanilla": "Classic Era",
  "settings.family.tbc": "Burning Crusade Classic",
  "settings.family.wrath": "Wrath of the Lich King Classic",
  "settings.family.cata": "Cataclysm Classic",
  "settings.family.mists": "Mists of Pandaria Classic",
  "settings.family.titan": "Titan",
  "settings.family.forever": "WoW: Forever",
  "settings.family.vanilla-legacy": "1.12 private server",
  "settings.family.tbc-legacy": "2.4.3 private server",
  "settings.family.wrath-legacy": "3.3.5a private server",
  "settings.family.cata-legacy": "4.3.4 private server",
  "settings.family.mists-legacy": "5.4.8 private server",
  "settings.omaddons.default_channel": "Channel for new installs",
  "settings.omaddons.default_channel.about": "Which releases a new install follows. Each addon can follow its own.",
  "settings.omaddons.default_channel.stable": "Stable",
  "settings.omaddons.default_channel.beta": "Beta",
  "settings.omaddons.default_channel.alpha": "Alpha",
  "settings.omaddons.running_policy": "Changes while a game runs",
  "settings.omaddons.running_policy.about": "Safe ones go through and take effect after a /reload or a restart. Settings are never written while a game runs.",
  "settings.omaddons.running_policy.safe": "Safe ones",
  "settings.omaddons.running_policy.refuse": "None",
  "settings.omaddons.running_policy.allow": "All",
  "settings.omaddons.auto_backup": "Automatic backups",
  "settings.omaddons.auto_backup.about": "A copy of a client's settings before a change and after you play, once a day. Free copies need a btrfs or xfs drive.",
  "settings.omaddons.auto_backup.daily": "Daily, free copies only",
  "settings.omaddons.auto_backup.daily-copy": "Daily, full copies where needed",
  "settings.omaddons.auto_backup.off": "Off",
  "settings.omaddons.check_interval_hours": "Check for updates every",
  "settings.omaddons.check_interval_hours.about": "After this long, a client's update check is due again. The panel checks then when its own check is on.",
  "settings.omaddons.update_min_age_hours": "Automatic updates wait",
  "settings.omaddons.update_min_age_hours.about": "How long a new release must have been known here before an automatic update takes it, so a broken one has time to be pulled. Update takes it at once.",

  // The restore chooser (1n2p.29, design doc §2.4).
  "restore.title.owner": "Restore {owner} settings on {client}",
  "restore.title.client": "Restore on {client}",
  "restore.title.backup": "Restore {owner} settings from which backup?",
  "restore.title.addon": "Whose settings, on {client}?",
  "restore.from": "From: {backup}",
  "restore.addon": "{owner} settings",
  "restore.addon.written": "{owner} settings (written by {version})",
  // One addon's settings from a backup that holds none of them (omad-8c50i.62): a clear
  // where the client has some now, else nothing to put back.
  "restore.clear": "Clear {owner} settings",
  "restore.clear.note": "Back to the addon's defaults. Undo brings them back.",
  "restore.addon.none": "None of them are in this backup.",
  // What each backup holds of one addon's settings, on its line in the backup step.
  "restore.backup.held": "{owner} settings",
  "restore.backup.none": "none of {owner} settings",
  // A folder whose settings a backup holds, with no addon omaddons manages over it.
  "restore.folder.note": "A folder omaddons doesn't manage",
  "restore.no_addon_settings": "It holds the game's own settings and no addon's.",
  "restore.whole": "All of {owner} settings",
  "restore.whole.note": "Your game options, keybindings, macros, chat and every addon's settings",
  "restore.one": "One addon's settings",
  "restore.label.addon": "Restore {owner} settings",
  "restore.label.whole": "Restore all of {owner} settings",
  "restore.none": "No backup of {client} can be restored.",
  // Why `r` opens nothing on a row (omad-8c50i.74): no backup could put its settings back
  // or clear them.
  "restore.no_settings": "{addon} has no saved settings yet.",
  "restore.no_backup": "No backup has {owner} settings.",
  "restore.not_addon.blizzard": "This error is from the game's own code, so there are no addon settings to restore.",
  "restore.not_addon.unknown": "omaddons can't tell which addon this error came from.",
  "restore.reading": "Reading backups…",
  "restore.failed": "Couldn't read {owner} backups.",
  "restore.unrestorable": "This backup can't be restored.",
  "restore.no_addons": "No addon's settings to choose.",
  "restore.blocked": "Quit {client} first.",
  "restore.blocked.unknown": "Quit {client} first: omaddons can't tell if it's running.",
  "restore.keys": "j/k to move, Enter to choose, Esc to go back",

  "sheet.title.forget": "Forget {client}?",
  "sheet.confirm.forget": "Forget {client}",

  "sheet.title.repair": "Repair: {problem}?",
  "sheet.title.repair.unnamed": "Repair this problem?",
  "sheet.confirm.repair": "Repair",

  "sheet.effect.dependency_added": "Also installs {name}, which {addon} needs.",
  "sheet.effect.dependency_added.any": "Also installs {name}, a new dependency.",
  "sheet.effect.dependency_added.unnamed": "Also installs a new dependency.",
  "sheet.effect.folders_removed": "Removes the folder {folder}. Undo brings it back.",
  "sheet.effect.folders_removed.unnamed": "Removes folders. Undo brings them back.",
  // Several, on a sheet whose lead doesn't say so: each is under Details.
  "sheet.effect.folders_removed.several": "Removes {n} folders. Undo brings them back.",
  "sheet.effect.local_changes_replaced": {
    "one": "Replaces 1 file you changed in {folders}. Undo brings it back.",
    "other": "Replaces {n} files you changed in {folders}. Undo brings them back."
  },
  "sheet.effect.local_changes_replaced.nowhere": {
    "one": "Replaces 1 file you changed. Undo brings it back.",
    "other": "Replaces {n} files you changed. Undo brings them back."
  },
  "sheet.effect.local_changes_replaced.unnamed": "Replaces files you changed. Undo brings them back.",
  "sheet.effect.source_changed": "{addon} will come from {source} now.",
  "sheet.effect.source_changed.unknown": "{addon} will come from another source now.",
  "sheet.effect.source_changed.unnamed": "An addon here will come from another source now.",
  "sheet.effect.channel_changed": "{addon} switches to {channel} releases.",
  "sheet.effect.channel_changed.unnamed": "An addon here switches to another release channel.",
  "sheet.effect.while_running.reload": { "one": "{clients} is running: then /reload in game.", "other": "{clients} are running: then /reload in game." },
  "sheet.effect.while_running.restart": { "one": "{clients} is running: then restart the game.", "other": "{clients} are running: then restart the game." },
  "sheet.effect.while_running.unnamed": "The game is running: then /reload in game.",
  "sheet.effect.reinstall": "Puts back {owner} files exactly as released.",
  "sheet.effect.reinstall.unnamed": "Puts back the files exactly as released.",
  "sheet.effect.force": "Takes over folders another addon owns.",
  "sheet.effect.downgrade": "Goes back to an older version ({from} → {to}).",
  "sheet.effect.downgrade.unnamed": "Goes back to an older version.",
  // `install --version --no-pin` (an addon page's Versions, 1n2p.24): the version chosen
  // goes in unpinned, and the panel asks after whether to pin it (omad-8c50i.87).
  "sheet.effect.unpinned": "Not pinned: the next update brings back the newest version.",
  // That question, once the version is in: Yes pins it there; Not now leaves it unpinned.
  "sheet.pin_ask.title": "Pin {addon} at {version}?",
  "sheet.pin_ask.lead": "Pinned, it stays at this version until you unpin it.",
  "sheet.pin_ask.confirm": "Pin it",
  "sheet.pin_ask.cancel": "Not now",
  "sheet.effect.unknown": "Also: {words}.",
  "sheet.effect.still_required": "Other addons still need {addon} and won't load without it.",
  "sheet.effect.adopt_unknown": "Folders nothing identifies stay as they are, unmanaged.",
  // A take-over's words (omad-kbtn): how sure omaddons is of each addon, and why each
  // folder it leaves stays.
  "sheet.effect.adopt_stays": { "one": "Stays as it is, unmanaged: {folders}.", "other": "Stay as they are, unmanaged: {folders}." },
  "sheet.effect.adopt_stays.client": { "one": "Stays as it is on {client}, unmanaged: {folders}.", "other": "Stay as they are on {client}, unmanaged: {folders}." },
  "sheet.adopt.stays_one": "{folder} ({why})",
  "sheet.adopt.why.guess": "only a guess at where it comes from",
  "sheet.adopt.why.cf_only": "only CurseForge knows it",
  "sheet.adopt.why.unknown": "nothing says where it comes from",
  "sheet.adopt.why.already_managed": "left over from an addon omaddons manages",
  "sheet.adopt.why.ignored": "left alone",
  "sheet.adopt.why.other": "not identified",
  "sheet.adopt.sure": "{addon} ({sure})",
  "sheet.adopt.exact": "exactly its newest release",
  "sheet.adopt.identified": "likely",
  "sheet.adopt.identified.files_differ": "likely: its files differ from the release",
  "sheet.adopt.identified.folder_set_differs": "likely: its folders differ from the release",
  "sheet.adopt.identified.not_verified": "likely: not compared with the release",
  "sheet.adopt.identified.not_verified_offline": "likely: not compared with the release (offline)",
  "sheet.adopt.identified.source_error": "likely: its release couldn't be checked",
  "sheet.adopt.guess": "a guess",
  "sheet.effect.still_required.unnamed": "Other addons still need what this removes and won't load without it.",
  // An install made under `--any-flavor` (omad-8c50i.71), as the Addons row's chip says it
  // (installed.chip.any_flavor).
  "sheet.effect.any_flavor": "Not made for {client}: it may not load.",
  "sheet.effect.any_flavor.unnamed": "Not made for this client: it may not load.",
  "sheet.effect.reload": "Then /reload in game.",
  "sheet.effect.restart": "Then restart the game.",
  "sheet.effect.changed_since": {
    "one": "Also undoes every play session since the restore: 1 file the game changed (undo data keeps it).",
    "other": "Also undoes every play session since the restore: {n} files the game changed (undo data keeps them)."
  },
  "sheet.effect.changed_since.uncounted": "Also undoes every play session since the restore (the files it changed can't be counted).",
  // A redo's (omad-8c50i.65): the play since the undo it undoes.
  "sheet.effect.changed_since.redo": {
    "one": "Also undoes every play session since the undo: 1 file the game changed (undo data keeps it).",
    "other": "Also undoes every play session since the undo: {n} files the game changed (undo data keeps them)."
  },
  // The undo of a redo's: the play since the redo it undoes.
  "sheet.effect.changed_since.again": {
    "one": "Also undoes every play session since the redo: 1 file the game changed (undo data keeps it).",
    "other": "Also undoes every play session since the redo: {n} files the game changed (undo data keeps them)."
  },
  "sheet.effect.restore_scope": "Also restores your game options, keybindings, macros, chat and every other addon's settings.",
  "sheet.effect.kept_backup": "Your current settings are kept as a backup first.",
  "sheet.effect.before_restore_skipped": "Today's settings won't be backed up first (this drive can't share files); undo still brings them back.",
  "sheet.effect.verified": "Checked against the backup's checksums.",
  "sheet.effect.settings_version": "Settings written by {addon} {captured}; installed now: {installed}.",
  "sheet.effect.not_in_backup": "{folder} isn't in this backup and stays as it is.",
  "sheet.effect.clears": "This backup has none of {owner} settings, so they go back to the addon's defaults. Undo brings them back.",
  "sheet.effect.busy": "{id} is in use and is kept.",
  "sheet.effect.forget_record": "omaddons keeps its record of {addons}.",
  "sheet.effect.delegated": "Also finishes the interrupted change {tx} ({direction}).",
  "sheet.item.prune_snapshots": "Delete {snapshots} on {client}",
  "sheet.effect.prune_final": "Those changes can no longer be undone; omaddons would delete these snapshots after its next change anyway.",
  "result.snapshots_pruned": "Deleted {snapshots} on {client}",
  // The Undo button's label and its run's (Model.lastChangeOf, omad-8c50i.22): the kind in
  // the undo sheet's words (sheet.change.*), clients by player name. An undo's undo is a
  // redo; its record doesn't say what it undid.
  "undo.label": "Undo {change} on {clients}",
  "undo.label.nowhere": "Undo {change}",
  "redo.label": "Redo on {clients}",
  "redo.label.nowhere": "Redo",
  // With no last change, or one the panel doesn't run (View.undoAction): the command is
  // for a terminal, never this text.
  "undo.last": "Undo last",
  "undo.why.nothing": "Nothing to undo",
  "undo.why.refused": "The panel doesn't run this undo",
  // Result lines (Model.commandResultLine, backupResultLine; omad-8c50i.22).
  "result.undo": "Undid the {change} on {clients}",
  "result.undo.nowhere": "Undid the {change}",
  // An undo of an undo (omad-8c50i.65).
  "result.redo": "Redid the change on {clients}",
  "result.redo.nowhere": "Redid the change",
  "result.undo.last_change": "last change",
  "result.undo.none": "Undid nothing",
  "result.undo.not_on": "not on {clients}: {why}",
  "result.undo.not_on.bare": "not on {clients}",
  "result.undo.repair": { "one": "Undid the repair on {clients} (1 change)", "other": "Undid the repair on {clients} ({n} changes)" },
  "result.undo.repair.nowhere": { "one": "Undid the repair (1 change)", "other": "Undid the repair ({n} changes)" },
  "result.redo.repair": { "one": "Redid the repair on {clients} (1 change)", "other": "Redid the repair on {clients} ({n} changes)" },
  "result.redo.repair.nowhere": { "one": "Redid the repair (1 change)", "other": "Redid the repair ({n} changes)" },
  "result.dismiss": { "one": "Marked 1 Lua error as seen on {clients}", "other": "Marked {n} Lua errors as seen on {clients}" },
  "result.dismiss.none": "No new Lua errors to mark as seen",
  "result.reject": "That change is no longer linked to the error",
  "result.restore.whole": "Restored {owner} game settings",
  "result.restore.whole.nowhere": "Restored the game settings",
  "result.restore.addons": "Restored {owners} settings on {client}",
  "result.restore.addons.nowhere": "Restored {owners} settings",
  "result.backup": "Backed up {clients}",
  "result.backup.none_made": "No backup was made",
  "result.backup.not_needed": "No backup was needed",
  "result.backup.failed": "{clients} failed: {why}",
  // A client forgotten (`targets rm`, omad-8c50i.54), by its player name.
  "result.forgot": "Forgot {client}",
  // An addon left alone for good, or asked about again (omad-take-over-follow-ups-hh9z7.4).
  "result.ignore": "omaddons won't ask about {addon} again. It stays as it is, unmanaged.",
  "result.unignore": "omaddons will ask about {addon} again.",
  // A change's result line (Model.resultLine, omad-8c50i.24): `verb` is RESULT_VERBS',
  // `addons` and `clients` counted ("3 addons").
  "result.done": "Done",
  "result.up_to_date": "Everything was up to date",
  "result.verb.adopt": "Took over",
  "result.changed": "{verb} {addons}",
  "result.changed.clients": "{verb} {addons} on {clients}",
  // One addon on one client (omad-sm4a4); a removal says "from", as its plan sheet asks.
  "result.changed.one": "{verb} {addon} on {client}",
  "result.changed.one.remove": "{verb} {addon} from {client}",
  "result.changed.failed": "{verb} {n} of {total}; {failure}",
  "result.item_failed": "{addon} failed: {why}",
  // The addon that failed, in a result of several clients (omad-take-over-follow-ups-hh9z7.5).
  "result.item_on": "{addon} on {client}",
  "result.backups_pruned": { "one": "Deleted 1 backup", "other": "Deleted {n} backups" },
  "result.and_more": "{text} (and {n} more)",
  // A repair's result line (doctorResultLine) and each change it makes or undoes
  // (repairActionLine).
  "repair.refused": "The repair was refused",
  "repair.failed": "The repair failed and was rolled back; nothing changed",
  "repair.remains": { "one": "1 finding remains", "other": "{n} findings remain" },
  "repair.partly": "Partly repaired ({changes}); {remains}",
  "repair.done": "Repaired: {action}",
  "repair.none": "Nothing was repaired",
  "repair.none.remains": "Nothing was repaired; {remains} (see Issues)",
  "repair.action.chmod": "chmod {mode} {path}",
  "repair.action.chmod.was": "chmod {mode} {path} (was {was})",
  "repair.action.readable_again": "{action} (readable by other users again)",
  "repair.action.rewrite": "Rewrite {path} (the old file is kept for undo)",
  "repair.action.rewrite.size": "Rewrite {path} ({size}; the old file is kept for undo)",
  "repair.action.create": "Create {path}",
  "repair.action.create.size": "Create {path} ({size})",
  "repair.action.reactivate": "Reactivate the interrupted change's journal ({path}); the next change finishes it",
  "repair.action.move": "Move {path} to {to}",
  // What differs between what the view showed and the plan (changeLines, changeHeading):
  // `addon` is its name, with its version where the line says one.
  "change.heading": "Changed since you looked",
  "change.heading.some": "Changed since you looked: {changes}",
  "change.heading.more": "Changed since you looked: {changes}; and {n} more",
  "change.an_addon": "an addon",
  "change.gone": "{addon} is no longer part of it",
  "change.gone.on": "{addon} on {client} is no longer part of it",
  "change.newest": "{addon} {version} is now the newest",
  "change.release": "{addon} is another release now",
  "change.asset": "{addon} comes in another file now ({asset})",
  "change.source": "{addon} comes from {source} now",
  "change.channel": "{addon} follows {channel} now",
  "change.at": "{addon} is at {version} now",
  "change.at.on": "{addon} on {client} is at {version} now",
  "change.unshown": "the view did not show {addon}'s {fields}",
  "change.unsaid": "omaddons did not say {addon}'s {fields}",
  "change.also": "Also: {item} (not in the view)",
  // One plan item as a line (planItemLine): "Update Foo v1 → v2 on retail", each part
  // left out when missing.
  "plan.item.update": "Update",
  "plan.item.install": "Install",
  "plan.item.remove": "Remove",
  "plan.item.reinstall": "Reinstall",
  "plan.item.change": "Change",
  "plan.item.on": "on {client}",
  "plan.item.from": "from {client}",
  "sheet.effect.keeps_copy": "Keeps a copy of {size} first, for undo.",

  "state.loading.updates": "Reading your addons…",
  "state.loading.installed": "Reading your addons…",
  "state.loading.search": "Searching…",
  "state.loading.issues": "Checking…",
  "state.loading.backups": "Reading backups…",
  "state.failed.updates": "Couldn't read your addons.",
  "state.failed.installed": "Couldn't read your addons.",
  "state.failed.search": "The search didn't finish.",
  "state.failed.issues": "Couldn't read the problems.",
  "state.failed.backups": "Couldn't read your backups.",
  "state.empty.updates": "All up to date. Checked {age}.",
  "state.empty.updates.client": "{client} is up to date. Checked {age}.",
  "state.empty.updates.unchecked": "Not checked for updates yet.",
  // No client in scope manages an addon (omad-8c50i.4): nothing to check yet.
  "state.empty.updates.none": "No addons yet. Find some in Search.",
  "state.empty.updates.none.client": "No addons on {client} yet. Find some in Search.",
  // Nothing managed in scope, and addons already there to take over (omad-8c50i.39): over
  // several clients, how many on how many of them; over one, that client. Each in folders
  // from a binary that counts folders only.
  "state.empty.take_over.clients": {
    "one": "No addons managed yet. omaddons can manage the 1 addon already on {m} of your clients safely as it is and nothing will be reinstalled or moved in the process.",
    "other": "No addons managed yet. omaddons can manage the {n} addons already on {m} of your clients safely as they are and nothing will be reinstalled or moved in the process."
  },
  "state.empty.take_over.clients.folders": {
    "one": "No addons managed yet. omaddons can manage the 1 folder already on {m} of your clients safely as it is and nothing will be reinstalled or moved in the process.",
    "other": "No addons managed yet. omaddons can manage the {n} folders already on {m} of your clients safely as they are and nothing will be reinstalled or moved in the process."
  },
  "state.empty.take_over.client": {
    "one": "No addons managed on {client} yet. omaddons can manage the addon already there safely as it is and nothing will be reinstalled or moved in the process.",
    "other": "No addons managed on {client} yet. omaddons can manage the {n} addons already there safely as they are and nothing will be reinstalled or moved in the process."
  },
  "state.empty.take_over.client.folders": {
    "one": "No addons managed on {client} yet. omaddons can manage the folder already there safely as it is and nothing will be reinstalled or moved in the process.",
    "other": "No addons managed on {client} yet. omaddons can manage the {n} folders already there safely as they are and nothing will be reinstalled or moved in the process."
  },
  "state.empty.installed": "No addons yet. Find some in Search.",
  "state.empty.installed.client": "No addons on {client} yet. Find some in Search.",
  "state.empty.search": "Type a name, or paste a link from GitHub, WoWInterface, Tukui or WowAce.",
  "state.empty.search.query": "Nothing found for “{query}”.",
  "state.empty.issues": "Nothing needs fixing.",
  "state.empty.issues.client": "Nothing needs fixing on {client}.",
  "state.empty.backups": "No backups yet.",
  "state.empty.backups.client": "No backups of {client} yet.",
  "state.loading.history": "Reading history…",
  "state.failed.history": "Couldn't read the history.",
  "state.empty.history": "No changes yet.",
  "state.empty.history.client": "No changes on {client} yet.",
  "state.what.history": "the history",
  "state.notice.history_skipped": "Some history can't be read and isn't listed.",
  "state.notice.history_truncated": "Only the newest {n} changes are listed.",

  "history.actor.human": "you, in a terminal",
  "history.actor.agent": "an agent",
  "history.actor.widget": "you, in the panel",
  "history.title.install": { "one": "Installed {addon}", "other": "Installed {n} addons" },
  "history.title.install.none": "Installed addons",
  "history.title.update": { "one": "Updated {addon}", "other": "Updated {n} addons" },
  "history.title.update.none": "Updated addons",
  "history.title.reinstall": { "one": "Repaired {owner} files", "other": "Repaired the files of {n} addons" },
  "history.title.remove": { "one": "Removed {addon}", "other": "Removed {n} addons" },
  "history.title.remove.none": "Removed addons",
  "history.title.adopt": { "one": "Took over {addon}", "other": "Took over {n} addons" },
  "history.title.adopt.none": "Took over addons",
  "history.title.sync": { "one": "Matched your addon list: {addon}", "other": "Matched your addon list: {n} addons" },
  "history.title.sync.none": "Matched your addon list",
  "history.title.pin": { "one": "Pinned {addon}", "other": "Pinned {n} addons" },
  "history.title.unpin": { "one": "Unpinned {addon}", "other": "Unpinned {n} addons" },
  "history.title.pin.none": "Pinned or unpinned addons",
  "history.title.skip": { "one": "Skipped a release of {addon}", "other": "Skipped releases of {n} addons" },
  "history.title.unskip": { "one": "Offered a release of {addon} again", "other": "Offered releases of {n} addons again" },
  "history.title.skip.none": "Changed the skipped releases",
  // An undo names what it undid (omad-8c50i.66): {what} is `undo.what.*` of the change
  // at the end of its chain of undos (a redo makes that change again).
  "history.title.undo": "Undid {what}",
  "history.title.undo.unknown": "Undid a change",
  "history.title.redo": "Redid {what}",
  "history.title.redo.unknown": "Redid a change",
  "history.title.restore": "Restored the settings",
  "history.title.restore.addons": { "one": "Restored {owner} settings", "other": "Restored the settings of {n} addons" },
  "history.title.repair": "Repaired a problem",
  "history.title.backup": "Backed up the settings",
  "history.title.config": "Changed a setting",
  "history.title.target": "Changed the clients",
  "history.title.auth": "Changed the GitHub token",
  "history.title.export": "Saved the addon list",
  "history.title.dismiss": "Marked Lua errors as seen",
  "history.title.widget": "Installed or removed the bar widget",
  "history.title.skill": "Installed the agent guide",
  "history.title.other": "Changed something",
  "history.item.settings": "every setting",
  "history.item.more": { "one": "1 more", "other": "{n} more" },
  "history.change.installed": "Installed {item}",
  "history.change.updated": "Updated {item}",
  "history.change.reinstalled": "Repaired the files of {item}",
  "history.change.removed": "Removed {item}",
  "history.change.adopted": "Took over {item}",
  "history.change.pinned": "Pinned {item}",
  "history.change.unpinned": "Unpinned {item}",
  "history.change.skip_marked": "Skipped {item}",
  "history.change.skip_cleared": "Offered {item} again",
  "history.change.skip_changed": "Skipped {item} and offered {cleared} again",
  "history.change.edited": "Changed {item}",
  "history.change.settings_restored": "Restored the settings of {item}",
  // What an undo (or a redo) did to one addon, in the past tense (omad-8c50i.66): the
  // effect undoEffect or undoDirection gives. {item} is the addon and the version the line
  // records ("BugSack v12.1.10"), or a skip's releases ("DBM 12.1.15").
  "history.change.undid.remove": "Removed {item}",
  "history.change.undid.put_back": "Put back {item}",
  "history.change.undid.back": "Took {addon} from {from} back to {to}",
  "history.change.undid.unmanage": "Stopped managing {addon}",
  "history.change.undid.manage": "Took over {addon} again",
  "history.change.undid.unpin": "Unpinned {addon}",
  "history.change.undid.pin": "Pinned {addon} again",
  "history.change.undid.unskip": "Offered {item} again",
  "history.change.undid.skip": "Skipped {item} again",
  "history.change.undid.files": "Put back {owner} files as they were",
  "history.change.undid.settings": "Put back {owner} settings as they were",
  "history.change.undid.as_was": "Put {addon} back as it was",
  "history.change.whole.settings_restored": "Restored every setting",
  "history.change.whole.reverted": "Put every setting back as it was",
  // The Lua errors linked to a change (RG-64): what came after it, never what it caused.
  // The grade is the `errors.confidence.` words.
  "history.linked.row": "Lua errors began after this: {addons}",
  "history.linked.addon": "{addon} ({confidence})",
  "history.linked.heading": "Lua errors that began after this",
  "history.linked.line": { "one": "{addon}: 1 error ({confidence})", "other": "{addon}: {n} errors ({confidence})" },
  "history.linked.line_on": { "one": "{addon} on {client}: 1 error ({confidence})", "other": "{addon} on {client}: {n} errors ({confidence})" },
  "history.reason": "“{reason}”",
  "history.filter": "Filter by addon, client, who or why",
  "history.chip.undone": "undone",
  "history.action.undo": "Undo",
  "history.action.redo": "Redo",
  // The undo's request, as the activity bar, History's recorded reason and the page's
  // one-client button say it (omad-8c50i.66): the plan sheet's question without its "?".
  "history.undo.label": "Undo {what}",
  "history.undo.label.unknown": "Undo the change",
  "history.redo.label": "Redo {what}",
  "history.redo.label.unknown": "Redo the change",
  "history.undo_last.unknown": "Undo: choose the change in History",
  "history.page.undo_all": "Undo all of it",
  "history.page.redo_all": "Redo all of it",
  "history.page.undo_on": "Undo on {client} only",
  "history.page.redo_on": "Redo on {client} only",
  // A change page's links (omad-8c50i.66): each line ends in a chevron whose tooltip says
  // what it opens.
  "history.page.open_addon": "Open {owner} page",
  "history.page.backup": "The backup it came from",
  "history.page.backup.open": "Open the backup's page",
  "history.page.gone": "This change isn't among the newest changes History reads any more.",
  "history.page.backup_made": "The backup it made",
  "history.page.backup_made_on": "{owner} backup",
  "page.section.changes": "Changes",
  "page.change": "{title} · {when}",
  "page.change.undone": "{title} · {when} · undone",
  "history.why.backup": "Nothing to undo. To remove the backup, delete it in Backups.",
  "history.why.export": "Nothing to undo: saving the addon list changed no addon.",
  "history.why.config": "Undo doesn't change a setting back. Change it again in Settings.",
  "history.why.target": "Undo doesn't change the clients back. Change them again in Settings.",
  "history.why.auth": "Undo doesn't bring back a GitHub token. Set it again in Settings.",
  "history.why.dismiss": "Marking errors as seen can't be undone.",
  "history.why.widget": "Undo doesn't install or remove the bar widget. Do it again from a terminal.",
  "history.why.skill": "Undo doesn't remove the agent guide. Delete its skill folder to remove it.",
  "history.why.old": "Made by an older omaddons, before changes were grouped: undo it from a terminal.",
  "history.why.undone": "It was already undone.",

  "time.just_now": "just now",
  "time.minutes": "{n} min ago",
  // How long ago, past an hour (Shared.sinceText).
  "time.hours_ago": { "one": "1 hour ago", "other": "{n} hours ago" },
  "time.days_ago": { "one": "1 day ago", "other": "{n} days ago" },
  // A list's last two joined (Shared.joinNames), and a list cut short.
  "list.and": "{names} and {last}",
  "list.and_more": "{items} and {n} more",
  "list.more": "(and {n} more)",
  // Counts and sizes as the panel shows them (View.popularityText, View.bytesText):
  // decimal units, as the desktop's file manager shows them.
  "number.thousands": "{n}k",
  "number.millions": "{n}M",
  "size.b": "{n} B",
  "size.kb": "{n} kB",
  "size.mb": "{n} MB",
  "size.gb": "{n} GB",
  "size.tb": "{n} TB",
  "time.hours": "{n} h ago",
  "time.yesterday": "yesterday {time}",
  "time.weekday": "{day} {time}",
  "time.day.today": "Today",
  "time.day.yesterday": "Yesterday",
  "time.day.date": "{d} {month}",
  "time.weekdays": "Sunday Monday Tuesday Wednesday Thursday Friday Saturday",
  "time.weekdays.short": "Sun Mon Tue Wed Thu Fri Sat",
  "time.months": "January February March April May June July August September October November December",
  "time.months.short": "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec",
  "state.notice.failed": "Couldn't read {what} again; showing what was read {age}.",
  "state.notice.check_unreachable": "Some sources didn't answer the last check; what they said before is shown.",
  "state.notice.check_unreachable_named": {
    "one": "Couldn't reach {sources}; showing what it said {age}.",
    "other": "Couldn't reach {sources}; showing what they said {age}."
  },
  "state.notice.check_failed": {
    "one": "1 addon couldn't be checked: its source didn't answer.",
    "other": "{n} addons couldn't be checked: their sources didn't answer."
  },
  "state.notice.check_stale": "Last checked {age}.",
  "state.notice.errors_partial": "Some errors couldn't be read yet: the game was writing. Read again after you quit.",
  "state.notice.backups_stale": "Backup details are out of date.",
  "state.notice.skipped.offline": "{sources} couldn't be searched: offline.",
  "state.notice.skipped.rate_limited": "{sources} couldn't be searched: it asked to wait until {time}.",
  "state.notice.skipped.rate_limited.untimed": "{sources} couldn't be searched: it asked to wait.",
  "state.notice.skipped.disabled": "{sources} couldn't be searched: turned off.",
  "state.notice.skipped.other": "{sources} couldn't be searched.",
  "state.what.updates": "your addons",
  "state.what.installed": "your addons",
  "state.what.search": "the search",
  "state.what.issues": "the problems",
  "state.what.backups": "your backups",
  "state.age.unknown": "earlier",
  "state.action.retry": "Try again",
  "state.action.check": "Check for updates",
  "state.action.search": "Search",
  "state.action.see_take_over": "See what can be taken over",
  "state.action.not_now": "Not now",
  "state.action.backup": "Back up now",
  "state.action.read_errors": "Read again",
  "state.action.refresh_backups": "Refresh",
  // Never "Updating…", a pending update's own verb (omad-8c50i.33).
  "state.refreshing": "Refreshing…",
  "state.refreshing.search": "Searching…",
  "state.loading.errors": "Reading the Lua errors…",
  "state.failed.errors": "Couldn't read the Lua errors.",
  "state.empty.errors": "No client records Lua errors here.",
  "state.empty.errors.client": "{client} records no Lua errors.",
  "state.what.errors": "the Lua errors",
  "state.missing": "{client} isn't on this computer any more",
  "state.missing.detail": "Its folder is gone, or the game was uninstalled.",
  "state.action.rescan": "Rescan clients",
  "state.action.forget": "Forget {client}",

  // The Addons view (1n2p.22, design doc §2.3, §6.3).
  "installed.source.unknown": "an unknown source",
  "installed.chip.modified": "changed on disk",
  "installed.chip.missing": "folder gone",
  "installed.chip.unindexed": "can't check files",
  "installed.chip.update": "update ready",
  "installed.chip.pinned": "pinned",
  "installed.chip.orphan": "not needed",
  "installed.chip.dependency": "dependency",
  "installed.chip.any_flavor": "not made for this client",
  "installed.meta.modified_files": { "one": "1 file changed on disk", "other": "{n} files changed on disk" },
  "installed.meta.modified": "files changed on disk",
  "installed.meta.missing": "its folder is gone",
  "installed.meta.orphan": "nothing needs it any more",
  "installed.meta.needed_by": "needed by {addons}",
  "installed.action.repair": "Repair",
  "installed.action.update": "Update",
  "installed.action.pin": "Pin",
  "installed.action.unpin": "Unpin",
  "installed.action.restore": "Restore its settings",
  "installed.action.remove": "Remove",
  "installed.count": "{shown} of {total}",
  "installed.filter": "Filter by name, source or state",
  "installed.sort.name": "Sorted by name",
  "installed.sort.recent": "Sorted by recently updated",
  "installed.sort.source": "Sorted by source",
  "installed.take_over.label": "Take over the addons on {client}",
  // Every client's take-over at once (omad-take-over-follow-ups-hh9z7.1).
  "installed.take_over.label.all": "Take over the addons on every client",
  // The addons omaddons doesn't manage, after each client's own rows
  // (omad-take-over-follow-ups-hh9z7.4): the section's sentence in a client's scope and
  // under All, what one row says, its buttons with their tooltips, and the addons a player
  // chose to leave alone, with theirs.
  "installed.unmanaged": {
    "one": "1 addon here was installed by hand or by another addon manager.",
    "other": "{n} addons here were installed by hand or by another addon manager."
  },
  "installed.unmanaged.client": {
    "one": "1 addon on {client} was installed by hand or by another addon manager.",
    "other": "{n} addons on {client} were installed by hand or by another addon manager."
  },
  "installed.unmanaged.unknown": "omaddons can't tell where it comes from",
  "installed.unmanaged.take_over": "Take over",
  "installed.unmanaged.take_over.tip": "omaddons will manage {addon} from now on, after a confirmation.",
  "installed.unmanaged.leave": "Don't ask again",
  // On two lines: the kit's button tooltip doesn't wrap.
  "installed.unmanaged.leave.tip": "omaddons will leave {addon} as it is and won't offer to take it over again.\nAsk again under Left alone.",
  "installed.unmanaged.ask": "Ask again",
  "installed.unmanaged.ask.tip": "omaddons will offer to take over {addon} again.",
  // One nothing identifies: no take-over is offered for it, before or after.
  "installed.unmanaged.ask.tip.unknown": "omaddons will list {addon} with the addons it doesn't manage again.",
  "installed.left_alone": "Left alone ({n})",
  "installed.left_alone.show": "Show the addons omaddons leaves alone",
  "installed.left_alone.hide": "Hide the addons omaddons leaves alone",
  // Sharing an addon set (1n2p.37): the Addons view's share line, the copy's and the
  // paste's labels and what each says, and the sheet of a pasted list.
  "share.copy": "Copy list",
  "share.paste": "Paste list",
  "share.copy.label": "Copy every client's addon list",
  "share.copy.label.client": "Copy {owner} addon list",
  "share.copy.done": { "one": "Copied the addon list of every client: 1 addon", "other": "Copied the addon list of every client: {n} addons" },
  "share.copy.done.client": { "one": "Copied {owner} addon list: 1 addon", "other": "Copied {owner} addon list: {n} addons" },
  "share.copy.nothing": "omaddons manages no addons yet, so there's no list to copy",
  "share.copy.nothing.client": "omaddons manages no addons on {client} yet, so there's no list to copy",
  "share.copy.failed": "Couldn't read the addon list to copy",
  "share.copy.too_large": "This addon list is longer than a paste can take ({kb} KB at most), so it isn't copied",
  "share.paste.label": "Use a pasted addon list",
  "share.paste.label.client": "Use a pasted addon list on {client}",
  // A pasted list the clients already match (omad-8c50i.86): the corner says so, in the
  // present tense, since nothing ran. The paste is the one preview whose press is the
  // preview itself, so it alone says that it found nothing to do.
  "share.paste.nothing": "Clients already match the list provided.",
  "share.paste.nothing.client": "{client} already matches the list provided.",
  "share.paste.unreadable": "Couldn't read the clipboard: wl-paste is missing, or it holds no text",
  "share.paste.empty": "The clipboard is empty. Copy an addon list first, then paste it here.",
  "share.paste.too_large": "The clipboard holds more than an addon list can ({kb} KB at most)",
  "share.paste.not_text": "The clipboard doesn't hold plain text",
  "share.paste.not_a_list": "The clipboard doesn't hold an addon list. Ask for one copied with Copy list.",
  "share.paste.invalid": "The pasted addon list has a mistake on line {line}; nothing ran",
  "share.paste.invalid.nowhere": "The pasted addon list has a mistake; nothing ran",
  "share.paste.invalid.unknown_family": "The pasted addon list names a game omaddons doesn't know on line {line}; nothing ran",
  "share.paste.invalid.duplicate": "The pasted addon list names one addon twice, on line {line}; nothing ran",
  "share.paste.invalid.newer_schema": "The pasted addon list was made by a newer omaddons; update omaddons to use it",
  "share.title.client": "Use the pasted addon list on {client}?",
  "share.title.clients": "Use the pasted addon list on {m} clients?",
  "share.confirm": { "one": "Make 1 change", "other": "Make {n} changes" },
  "share.group.conflict": "Conflicts",
  "share.group.new": "New",
  "share.group.unchanged": "Unchanged",
  "share.group.left": "Left out",
  "share.item.updated": "{from} → {to}",
  "share.item.pinned": "pinned at {version}",
  "share.item.unpinned": "no longer pinned at {version}",
  "share.item.edited": "its settings change",
  "share.item.other_source": "installed here from another source; kept as it is",
  "share.item.failed": "can't be installed on {client}",
  "share.item.failed.not_found": "not found",
  "share.item.failed.no_compatible_release": "no version for {client}",
  "share.item.failed.source_disabled": "its source is turned off",
  "share.item.failed.ref_ambiguous": "names more than one addon",
  "share.item.duplicate": "listed twice",
  "share.item.skipped": "left as it is",
  "share.effect.unknown_target": "Part of the list is for a client that isn't on this computer; it's left out.",
  "share.effect.unknown_key": "The list has settings omaddons doesn't know; they're ignored.",
  "share.lead": { "one": "This makes 1 change on {clients} to match the list.", "other": "This makes {n} changes on {clients} to match the list." },
  "share.lead.one": "This makes 1 change on {clients} to match the list: {item}.",
  "share.lead.kept": "Addons the list doesn't have stay as they are.",
  "share.result": { "one": "Matched the addon list: 1 addon changed", "other": "Matched the addon list: {n} addons changed" },
  "share.result.clients": { "one": "Matched the addon list: 1 addon changed on {m} clients", "other": "Matched the addon list: {n} addons changed on {m} clients" },
  "share.result.none": "Matched the addon list: nothing changed",
  "share.result.kept": { "one": "1 kept as it is", "other": "{n} kept as they are" },
  "share.result.failed": "{addon} failed: {why}",
  "share.result.more": "(and {n} more)",
  "sheet.group": "{client} · {group}",

  // The Errors view and its page (1n2p.27, design doc §6.6).
  "errors.source.high": "probably caused by it",
  "errors.source.medium": "maybe caused by it",
  "errors.source.low": "possibly caused by it",
  "errors.source.library": "in a library {addon} bundles",
  "errors.source.blizzard": "in the game's own code",
  "errors.source.unknown": "source unknown",
  "errors.source.blocked": "blocked call from {addon}",
  "errors.source.taint": "probably caused by its taint",
  "errors.message.custom": { "one": "a message from the addon (1 character)", "other": "a message from the addon ({chars} characters)" },
  "errors.new": "{n} new",
  "errors.new_one": "new",
  "errors.last_seen": "last {age}",
  "errors.last_session": "last session {age}",
  "errors.update_chip": "update available (may fix it)",
  "errors.action.update": "Update {addon}",
  "errors.action.copy": "Copy report",
  "errors.action.open": "Show its errors",
  "errors.partial": "Some errors couldn't be read: the game was writing.",
  "errors.unreadable": "Lua errors weren't read: the AddOns folder can't be read.",
  "errors.unlisted": "Some Lua errors may be missing: a folder under WTF can't be opened.",
  "errors.received": { "one": "1 error sent by other players (not counted)", "other": "{n} errors sent by other players (not counted)" },
  "errors.capture.none": "Lua errors aren't recorded on {client}: install BugGrabber to record them.",
  // When an error began, and the change before it (RG-60, design 7.3.1 and 7.7). The
  // confidence words, as `errors` prints them.
  "errors.confidence.high": "likely",
  "errors.confidence.medium": "possible",
  "errors.confidence.low": "weak",
  "errors.tag.update": "after update",
  "errors.tag.change": "after a change",
  "errors.first_seen.observed": "Appeared by {date}",
  "errors.first_seen.baseline": "Already there when omaddons first looked; its age is unknown",
  "errors.first_seen.related": "Like an error known since {date}; not treated as new",
  "errors.first_seen.unknown": "This file could not be read completely",
  "errors.first_seen.reason.first_read": "Already there when omaddons first read this file; its age is unknown",
  "errors.first_seen.reason.new_generation": "Already there when this file was reset or put back; its age is unknown",
  "errors.first_seen.reason.coverage_incomplete": "First found while a file could not be read whole, so omaddons can't say it is new",
  "errors.first_seen.reason.absence_unproven": "This file could not be read completely, so omaddons can't tell when this began",
  "errors.first_seen.reason.ledger_full": "omaddons keeps no more records for this client, so it can't tell when this began",
  "errors.first_seen.reason.ledger_busy": "Another omaddons was recording at the same moment, so this read wasn't kept",
  "errors.first_seen.reason.ledger_unavailable": "omaddons couldn't record this read, so it can't tell when this began",
  "errors.unknown.mark": "omaddons didn't look at this file during that change, so it can't count the sessions between",
  "errors.unknown.sessions": "The session numbers don't fit together, so omaddons can't count the sessions between",
  "errors.unknown.running": "omaddons couldn't tell whether the game was running during that change",
  "errors.unknown.accounts": "omaddons couldn't tell which account was playing during that change",
  "errors.unknown.time": "This error's own time isn't one omaddons can trust",
  "errors.unknown.client_version": "The game's version at one of the two reads is unknown",
  "errors.unknown.dependencies": "A folder on a dependency changed again since, so omaddons didn't count that link",
  "errors.unknown.transition": "The versions that change moved are no longer known",
  "errors.link.expired": "Recorded {date}, more than 30 days ago",
  "errors.link.database_replaced": "Recorded {date}; this file has been replaced since",
  "errors.link.rejected": "You said this isn't the cause",
  // The error page's section (RG-61, design 5.1).
  "errors.change.heading": "What changed before this",
  "errors.change.when": "the {kind} {when}",
  "errors.change.moved": "{addon} {from} → {to}",
  "errors.change.same_session": "It may have begun before the change",
  "errors.change.clean": { "one": "1 session ran without it first", "other": "{n} sessions ran without it first" },
  "errors.change.game_updated": "The game also updated since ({from} → {to})",
  "errors.change.action.rollback": "Go back",
  "errors.change.action.undo": "Undo that change",
  "errors.change.action.update": "Update",
  // Gone back from, and the error came back (RG-42): it weakens the link, and clears no
  // release.
  "errors.change.returned": "Also seen after going back to {from}, so {to} may not be the cause",
  "errors.change.action.unskip": "Offer {to} again",
  // The link is wrong (RG-80): the error stays, and that change is no longer named for it.
  "errors.change.action.reject_link": "Not this update",
  "errors.change.action.reject_link.other": "Not this change",
  "errors.capture.unknown": "Lua errors aren't recorded on {client}, and no BugGrabber build for it is known.",
  "errors.capture.install": "Install BugGrabber",
  "errors.none": "No Lua errors",
  "errors.copied": "Copied the report on {addon}",
  "errors.copy_failed": "Couldn't copy (wl-copy is missing)",
  "errors.raw.show": "Show raw details",
  "errors.raw.hide": "Hide raw details",
  "errors.raw.warning": "Raw details may contain other players' names and your own code.",
  "errors.raw.reading": "Reading the raw details…",
  "errors.raw.failed": "Couldn't read the raw details.",
  "errors.report.head": "{addon} {version} on {client}{client_version}",
  "errors.report.where": "at {location} · {times}",

  // The panel's hero, the same on every screen (omad-224l).
  "panel.title": "omaddons",
  // The scope's name, which its dropdown does not show (a screen reader says it).
  "panel.scope.label": "Client",
  // The key reference's title: where its keys apply.
  "keys.title": "Keys · {where}",
  "keys.where.card": "Problem card",

  // The clients (design doc §2.1, §2.2): the scope's words, and a group's header.
  "client.all": "All clients",
  "client.running": "running",
  "client.running_unknown": "can't tell if running",
  "client.not_found": "not found",
  "client.choose": "Choose a client first: t, or a row of one",

  // The bar button's tooltip (1n2p.16, design doc §2.5, §6.4).
  "bar.starting": "Asking omaddons…",
  "bar.missing": "Can't find omaddons",
  "bar.failed": "omaddons ran into a problem",
  "bar.unreachable": "omaddons didn't answer",
  "bar.stale": "Last heard from omaddons {age}",
  "bar.empty": "No World of Warcraft here yet",
  "bar.errors": { "one": "1 new Lua error", "other": "{n} new Lua errors" },
  "bar.urgent": { "one": "1 problem needs attention", "other": "{n} problems need attention" },
  "bar.updates": { "one": "1 update", "other": "{n} updates" },
  "bar.problems": { "one": "1 problem", "other": "{n} problems" },
  "bar.client": "{client} · {facts}",
  "bar.running_unknown": "Can't tell if the game is running",
  "bar.checked": "Updates checked {age}",
  "bar.unchecked": "Not checked for updates yet",
  // The check (⟳, c, the bar's right click): it asks the addon sources for newer
  // releases, so it names updates, never "refresh" (omad-8c50i.9).
  "check.action": "Check for updates",
  "check.running": "Checking for updates…",
  // The panel's footer says only what is unusual (omad-8c50i.9): when updates were last
  // checked, while a client in scope manages an addon, and which client runs.
  "footer.checked": "Updates checked {age}",
  "footer.running": "{clients} running",
  "footer.running.scope": "running",
  "bar.no_addons": "No addons yet",
  "bar.hints": "Left: open · Middle: {view} · Right: check for updates",
  "bar.hints.broken": "Left: open to see what to do",
  // The bar button and its badge as a screen reader names them (1n2p.40).
  "bar.accessible": "WoW addons",
  "bar.accessible.summary": "WoW addons: {summary}",
  "badge.urgent": "{count} needing attention",
  "badge.updates": "{count} updates",
  // The shared components' words for a screen reader (1n2p.40).
  "tab.count.urgent": "{count}, needs attention",
  "progress.working": "working",
  "progress.percent": "{n} percent",
  "row.versions": "{from} to {to}",
  "row.version": "{to}",

  // The cards shown when omaddons cannot be used (1n2p.34, design doc §6.4).
  "card.missing.title": "Can't find omaddons",
  "card.missing.sentence": "The panel runs omaddons from your PATH and found none there. Install it with {command}, then press Retry.",
  // The `binary` setting names a path where nothing starts.
  "card.missing.set": "Nothing starts at {path}, the binary set in the panel's settings. Install omaddons with {command}, or clear that setting, then press Retry.",
  // The commands the cards show and copy, for the player to run; the panel runs none
  // (omad-widget-plugin-3bcbh.4). `{id}` is the panel's plugin id.
  "card.missing.command": "mise use -g github:a44-io/omaddons",
  "card.malformed.title": "omaddons didn't answer",
  "card.malformed.sentence": "It stopped before it said anything the panel can read.",
  "card.oversized.title": "omaddons didn't answer",
  "card.oversized.sentence": "Its answer was larger than the panel reads.",
  "card.timeout.title": "omaddons didn't answer in time",
  "card.timeout.sentence": "It was still working after {seconds} seconds, so the panel stopped it.",
  "card.stuck.title": "omaddons stopped answering",
  "card.stuck.sentence": "It did not end even when stopped, so the panel let it go and freed its worker.",
  // Another contract (omad-widget-plugin-3bcbh.4): read-only until the player upgrades
  // omaddons, or updates the panel through Omarchy.
  "card.too_old.title": "omaddons is older than this panel needs",
  "card.too_old.sentence": "It answers in contract {theirs}, and this panel reads {needs} or later. Upgrade it with {command}, then press Retry; until then the panel only shows what it read last.",
  "card.too_old.command": "mise upgrade github:a44-io/omaddons",
  "card.too_new.title": "This panel is older than omaddons",
  "card.too_new.sentence": "omaddons answers in contract {theirs}, which this panel can't read. Update the panel with {command}, then press Retry; until then it only shows what it read last.",
  "card.too_new.unreadable": "a version this panel can't read",
  "card.too_new.command": "omarchy plugin update {id}",
  "card.retrying": "The panel tries again by itself.",
  "card.action.retry": "Retry",
  "card.action.copy_command": "Copy command",
  "card.action.copy_details": "Copy details",
  // A failure card's disclosure of the CLI's own message (omad-8c50i.18).
  "card.action.details": "Details",
  "card.action.hide_details": "Hide details",
  // A failure's fix that searches for a name nothing is known for (omad-z5il).
  "card.action.search_for": "Search for it",
  "card.copied": "Copied",
  // A failure's or a failed item's fix, named from its argv's command (Model.fixLabel,
  // omad-8c50i.17): never the command line, which only Copy command copies. The rest of
  // the table is the Issues view's own words (issues.fix.*).
  "card.fix.install": "Install {name}",
  "card.fix.install.from": "Install from {source}",
  // An install its client's rules refuse, made anyway (`--any-flavor`, omad-8c50i.71):
  // its plan sheet says it is not made for that client.
  "card.fix.install_anyway": "Install anyway",
  // A refused restore's choice that names a folder, after the card's "Restore ".
  "card.choice.folder": "the {folder} folder",
  "card.fix.search": "Search for {name}",
  "card.fix.take_over": "Take over",
  "card.fix.undo": "Undo",
  "card.fix.explain": "Explain",
  "card.fix.try": "Try the fix",
  "card.fix.try_another": "Try another way",
  // A read the CLI offered as a fix, where the panel shows it (omad-8c50i.63): the
  // button goes to that view, and the card goes.
  "card.fix.backups": "Show {owner} backups",
  "card.fix.backups.all": "Show the backups",
  "card.fix.history": "Open History",
  // An addon's read (`info`), on its page, which says what each client can take
  // (omad-8c50i.71).
  "card.fix.page": "Open its page",

  // A failure's details, for a bug report (Copy details).
  "details.what": "What: {what}",
  "details.unknown": "unknown",
  "details.command": "Command: {command}",
  "details.ended": "Ended: {how}, {code}",
  "details.no_exit": "no exit code",
  "details.exit": "exit code {code}",
  "details.panel": "Panel: omaddons {version}",
  "details.output": "Last output:",
  "details.outcome.missing": "not found",
  "details.outcome.malformed": "an answer the panel can't read",
  "details.outcome.oversized": "an answer too large to read",
  "details.outcome.timeout": "timed out",
  "details.outcome.stuck": "still running after SIGKILL, let go",
  "details.outcome.cancelled": "stopped",
  "details.outcome.failed": "failed",
  "details.outcome.ok": "answered",
  "details.outcome.incompatible": "answered as another omaddons build",
  "details.outcome.unknown": "unknown",

  // A request that ended with no envelope, in the failure card.
  "failure.timeout": "{label} didn't finish: omaddons took too long",
  "failure.malformed": "{label}: omaddons answered with something the panel can't read",
  "failure.oversized": "{label}: omaddons' answer was too large to read",
  "failure.cancelled": "{label} was stopped",
  "failure.stuck": "omaddons stopped answering during {label}; the panel freed its worker and goes on",
  "failure.missing": "Can't find omaddons",
  "failure.other": "{label} didn't finish ({outcome})",
  // A change or read that answered with a failure and no message of its own.
  "failure.failed": "{label} didn't work",

  // The first run (1n2p.32, design doc §6.4).
  "welcome.title": "No World of Warcraft here yet",
  "welcome.sentence": "omaddons looked where Battle.net, Steam, Lutris, Heroic and Bottles keep their games, in ~/Games and in ~/.wine. Install the game with one of them and scan again, or add the folder where it is.",
  "welcome.rescan": "Scan again",
  "welcome.add": "Add a client folder",
  "addclient.title": "Add a client",
  "addclient.sentence": "The folder that holds the game: the one with Wow.exe (or WowClassic.exe) and its Interface folder, or the one above _retail_ and _classic_. Type it from / or ~/.",
  "addclient.placeholder": "~/Games/World of Warcraft",
  // The box's name to a screen reader: its placeholder is an example, never its name.
  "addclient.field": "The game's folder",
  "addclient.add": "Add",
  "addclient.adding": "Adding…",
  "addclient.result": "Added {clients}",
  "addclient.result.none": "Nothing new to add: omaddons knows this client already",
  "addclient.error.empty": "Type the folder's path first.",
  "addclient.error.relative": "Type the whole path, from / or ~/.",
  "addclient.error.bad": "That isn't a path a folder can have: one line, at most 4096 bytes.",
  // A path copied from a Windows guide (C:\Program Files (x86)\World of Warcraft): a
  // whole path, of a computer this one is not (omad-8c50i.55).
  "addclient.error.windows": "That's a Windows path. Type where the game's folder is on Linux, inside Wine's drive_c folder.",
  // Browse (omad-8c50i.70): the desktop's folder chooser beside the box, its window
  // titled in these words (Model.folderPickArgv); the button named for what it opens.
  "addclient.browse": "Browse",
  "addclient.browse.named": "Choose the folder in a window",
  "addclient.pick.title": "Choose the game's folder",
  "addclient.browse.waiting": "Waiting for the folder window…",
  "addclient.browse.failed": "The folder window didn't open. Type the folder's path instead.",

  // A change a crash or a reload cut off (1n2p.34).
  "interrupted.title.none": "A change was interrupted",
  "interrupted.title.one": "A change on {clients} was interrupted",
  "interrupted.title.many": "Changes on {clients} were interrupted",
  "interrupted.sentence": "omaddons finishes or undoes it before the next change. See what it would do first.",
  "interrupted.action": "See what to do",

  // The Issues view and a problem's page (1n2p.28, design doc §2.3, §6.3, §6.5).
  "issues.severity.P0": "Broken",
  "issues.severity.P1": "Needs attention",
  "issues.severity.P2": "Worth fixing",
  "issues.severity.P3": "Minor",
  "issues.section.machine": "This computer",
  "issues.section.suggested": "Suggested",
  "issues.section.notes": "Notes",
  "issues.count": { "one": "1 problem", "other": "{n} problems" },
  "issues.fix.repair": "Repair",
  "issues.fix.reinstall": "Repair {addon}",
  "issues.fix.update_all": "Update all",
  "issues.fix.update_client": "Update {client}",
  "issues.fix.update_addon": "Update {addon}",
  "issues.fix.backup_client": "Back up {client}",
  "issues.fix.backup_all": "Back up every client",
  "issues.fix.check": "Check for updates",
  "issues.fix.refresh": "Refresh",
  "issues.fix.errors": "Read Lua errors",
  "issues.fix.backups": "Refresh backups",
  "issues.fix.addons": "Show {owner} addons",
  "issues.fix.take_over": "Take over {owner} addons",
  "issues.fix.take_over_all": "Take over all",
  "issues.fix.addons.all": "Show the addons",
  "issues.fix.remove": "Remove {addons}",
  "issues.fix.other": "Run the fix",
  "issues.explain": "Explain",
  "issues.copy": "Copy command",
  "issues.copied": "Copied",
  "issues.terminal.forced": "This needs your go-ahead, which the panel never gives: read the explanation, then run it in a terminal.",
  "issues.terminal.forced.unexplained": "This needs your go-ahead, which the panel never gives: run it in a terminal.",
  "issues.terminal.other": "The panel never runs this one: run it in a terminal.",
  "issues.suggest.update": { "one": "1 update is waiting on {client}.", "other": "{n} updates are waiting on {client}." },
  "issues.suggest.update.clients": { "one": "1 update is waiting.", "other": "{n} updates are waiting on {m} clients." },
  "issues.suggest.update.unknown": "Updates are waiting.",
  "issues.suggest.check_updates": "Not checked for updates lately.",
  "issues.suggest.adopt": {
    "one": "1 addon on {client} was installed by hand or by another addon manager.",
    "other": "{n} addons on {client} were installed by hand or by another addon manager."
  },
  // From a binary that counts folders only (omad-8c50i.8).
  "issues.suggest.adopt.folders": {
    "one": "1 folder on {client} was installed by hand or by another addon manager.",
    "other": "{n} folders on {client} were installed by hand or by another addon manager."
  },
  "issues.suggest.adopt.unknown": "Addons on {client} were installed by hand or by another addon manager.",
  // Several clients' take-overs as one, as a bare `adopt` folds them
  // (omad-take-over-follow-ups-hh9z7.1); in folders from a binary that counts folders only.
  "issues.suggest.adopt.clients": {
    "one": "1 addon was installed by hand or by another addon manager.",
    "other": "{n} addons on {m} clients were installed by hand or by another addon manager."
  },
  "issues.suggest.adopt.clients.folders": {
    "one": "1 folder was installed by hand or by another addon manager.",
    "other": "{n} folders on {m} clients were installed by hand or by another addon manager."
  },
  "issues.suggest.adopt.clients.unknown": "Addons on your clients were installed by hand or by another addon manager.",
  "issues.suggest.check_errors": "Lua errors changed since they were last read.",
  // The keybinding tip, the one suggestion the panel makes itself (omad-8c50i.21): its
  // line binds a key to the panel (`issues.keyhint.name` is the binding's label).
  "issues.suggest.keyhint": "Open this panel with a key.",
  "issues.suggest.keyhint.sentence": "Add this line to ~/.config/hypr/bindings.lua. Any free key will do, and it opens and closes the panel.",
  "issues.keyhint.name": "WoW addons",
  "issues.keyhint.copy": "Copy the line",
  "issues.keyhint.not_now": "Not now",
  "issues.suggest.backup_create": "{client} has no recent backup of its settings.",
  "issues.suggest.refresh_backups": "{owner} backup details are out of date.",
  "issues.suggest.reinstall_widget": "The panel is out of date.",
  "issues.suggest.remove_orphans": "Nothing on {client} needs {addons} any more.",
  "issues.suggest.forget_target": "{client} isn't on this computer any more.",
  "issues.suggest.inspect": "Some addons on {client} need a look.",
  "issues.suggest.reinstall": "{addon} on {client} isn't as it was installed: files changed, or a folder is gone.",
  "issues.suggest.status": "omaddons hasn't looked for your clients yet.",
  "issues.suggest.other": "omaddons suggests this next step.",
  "issues.note.unknown_flavor": "A client's game version isn't recognized, so omaddons treats it carefully.",
  "issues.note.client_not_launched_since_patch": "A client hasn't started since its last patch. Start it once.",
  "issues.note.target_key_duplicate": "Two clients claim to be the same install (a copied folder?).",
  "issues.note.target_addons_shared": "Two clients share one AddOns folder. Manage those addons from one of them.",
  "issues.note.snapshot_cap_exceeded": "A client's undo data is over its size limit.",
  "issues.note.unknown_flavor.named": "{client}'s game version isn't recognized, so omaddons treats it carefully.",
  "issues.note.client_not_launched_since_patch.named": "{client} hasn't started since its last patch. Start it once.",
  "issues.note.target_key_duplicate.named": "{clients} claim to be the same install (a copied folder?).",
  "issues.note.target_addons_shared.named": "{clients} share one AddOns folder. Manage those addons from one of them.",
  "issues.note.snapshot_cap_exceeded.named": "Undo data for {client} is over its size limit.",
  "issues.note.restore_rolled_back": "An interrupted restore was undone; the settings it replaced are kept as a backup.",
  "issues.note.config_unknown_key": "config.toml has a setting omaddons doesn't know.",
  "issues.note.discovery_truncated": "Not every folder was searched for clients. Add a missing client by its folder.",
  "issues.note.catalog_override_invalid": "One of your catalog files was skipped: it has a mistake.",
  "issues.note.history_lines_skipped": "Some history can't be read, and isn't listed.",
  "issues.page.reading": "Reading the explanation…",
  "issues.page.failed": "Couldn't read the explanation: {why}",
  "issues.page.gone": "omaddons no longer reports this problem.",
  "issues.errors_title": "Lua errors on {client}",

  // The addon page (1n2p.23, design doc §2.4, §6.3).
  "page.by": "by {author}",
  // Its byline under the name (omad-8c50i.53): the source, which starts the line, in
  // sentence case and in the glossary's words (never "git by …").
  "page.byline": "{source} by {author}",
  "page.source.gh": "GitHub",
  "page.source.wowi": "WoWInterface",
  "page.source.tukui": "Tukui",
  "page.source.wowace": "WowAce",
  "page.source.git": "A git repository",
  "page.source.file": "A file",
  "page.updated": "updated {age}",
  "page.installed": "{version} installed",
  "page.installed.unknown": "installed",
  "page.update": "{version} available",
  "page.channel": "{channel} releases",
  "page.not_installed": "not installed",
  "page.compat.works": "works here",
  "page.compat.likely": "probably works here",
  "page.compat.not": "not made for this client",
  "page.compat.older": "an older version, {version}, works here",
  "page.install_here": "Install here",
  "page.web": "Web page",
  // What `y` copied, in the corner toast (omad-8c50i.51): never the ref itself; Search
  // opens it, except a local file's.
  "page.copied": "Copied {owner} source: paste it in Search to open its page",
  "page.copied.local": "Copied {owner} source",
  "page.section.clients": "On each client",
  "page.section.notes": "What's new",
  "page.section.folders": "Folders",
  "page.section.needs": "Needs",
  "page.section.needed_by": "Needed by",
  "page.section.errors": "Lua errors",
  // What's new with nothing newer than the installed release (omad-8c50i.52): "newer"
  // only against the installed version; that release's own notes follow when the CLI
  // sends them.
  "page.notes.current": "No release is newer than the one installed.",
  // Why there are no release notes at all, by `changelog_unavailable` (omad-8c50i.52):
  // the addon page's What's new and an Updates row's notes say the same.
  "notes.why.not_supported": "Its source has no release notes.",
  "notes.why.no_releases": "Its source lists no releases.",
  "notes.why.offline": "Not read: omaddons is offline.",
  "notes.why.fetch_failed": "Its source didn't answer.",
  "notes.why.other": "No release notes.",
  "page.needs.missing": "{name} (not installed)",
  // Install it, beside a missing dependency (omad-z3ur): on the cursored client line's client.
  "page.needs.install": "Install it on {client}",
  "page.needs.install.any": "Install it",
  "page.needs.choose": "Choose a client line where it's installed first: Install it acts on that client",
  "page.notes.fold": "Fold",
  "page.notes.unfold": "Show all",
  "page.folders.left_out": "{client} leaves out {folders}",
  "page.folders.missing": { "one": "{folders} is gone from {client}", "other": "{folders} are gone from {client}" },
  "page.folders.shared": "{client} shares its AddOns folder with {others}",
  "page.errors.count": { "one": "1 error on {client}", "other": "{n} errors on {client}" },
  "page.reading": "Reading about it…",
  "page.failed": "Couldn't read more about it: {why}",
  "page.why.offline": "Not checked: omaddons is offline.",
  "page.why.not_found": "Its source knows no such project.",
  "page.why.rate_limited": "GitHub asked to wait; try again later.",
  "page.why.fetch_failed": "Its source didn't answer.",
  "page.why.source_disabled": "Its source is turned off.",
  "page.why.not_supported": "Its source says nothing more about it.",
  "page.why.source_has_no_metadata": "Its source says nothing more about it.",
  "page.why.other": "Nothing more is known about it.",
  // An addon page's Versions (1n2p.24): `v` on a client line.
  "page.section.versions": "Versions on {client}",
  "page.versions.hint": "Versions and channels",
  "page.versions.hint.no_channels": "Versions",
  "page.versions.choose": "Choose a version to install",
  "page.versions.older": "Look for an older version made for this client",
  "page.versions.reading": "Listing its releases…",
  "page.versions.failed": "Couldn't list its releases: {why}",
  "page.versions.why.source_lists_latest_only": "Its source offers only its newest release.",
  "page.versions.why.source_disabled": "Its source is turned off.",
  "page.versions.why.offline": "Not listed: omaddons is offline.",
  "page.versions.why.not_found": "Its source knows no such project.",
  "page.versions.why.rate_limited": "GitHub asked to wait; try again later.",
  "page.versions.why.fetch_failed": "Its source didn't answer.",
  "page.versions.why.other": "Its source listed no releases.",
  "page.versions.installed": "installed",
  "page.versions.pinned": "pinned",
  "page.versions.pinned.by_you": "pinned by you",
  "page.versions.pinned.fixed": "installed as a fixed version",
  "page.versions.install": "Install this version",
  "page.versions.install.label": "Install {addon} {version} on {client}",
  "page.versions.unsafe": "This version's name can't be passed on safely.",
  "page.versions.channel.stable": "Follow stable releases",
  "page.versions.channel.beta": "Follow betas",
  "page.versions.channel.alpha": "Follow alphas",
  "page.versions.channel.label": "Follow {channel} releases of {addon} on {client}",
  "page.versions.following": "following",
  "page.versions.newest": "newest listed: {version}",
  "page.versions.none_listed": "none listed",
  "page.versions.undo": "Undo the update from {when}",
  "page.versions.undo.others": { "one": "it also undoes 1 other addon", "other": "it also undoes {n} other addons" },

  "source.catalog": "omaddons' catalog",
  "source.github": "GitHub",
  "source.wowi": "WoWInterface",
  "source.tukui": "Tukui",
  "source.wowace": "WowAce",
  "source.git": "a git repository",
  "source.file": "a file",

  "search.box": "Search addons, or paste a link",
  // A result's popularity (View.popularityText): `n` a count as number.* says it.
  "search.popularity.downloads": "{n} downloads",
  "search.popularity.stars": "{n} stars",
  "search.verdict.works": "Works on {client}",
  "search.verdict.likely": "Probably works on {client}",
  "search.verdict.unknown": "Not known yet for {client}",
  "search.verdict.abandoned": "Not updated in two years",
  "search.verdict.not": "Not made for {client}",
  "search.verdict.installed": "Already on {client}",
  "search.verdict.all.works": { "one": "Works on 1 of {m} clients", "other": "Works on {n} of {m} clients" },
  "search.verdict.all.works_likely": "Works on {n} of {m} clients, probably on {k} more",
  "search.verdict.all.likely": { "one": "Probably works on 1 of {m} clients", "other": "Probably works on {n} of {m} clients" },
  "search.verdict.all.unknown": "Not known yet where it works",
  "search.verdict.all.not": "Not made for these clients",
  "search.note.not": "{words}: nothing to install there.",
  "search.note.unknown": "Not known yet where it works: Enter opens its page, which checks.",
  "search.note.installed": "Already installed on {client}.",
  "search.note.installed_where": "Already installed where it works.",
  "search.chip.installed": "installed",
  "search.chip.installed.version": "installed {version}",
  "search.chip.installed.on": "installed on {clients}",
  "search.chip.installed.clients": "installed on {n} clients",
  "search.chip.catalog": "checked by omaddons",
  "search.meta.updated": "updated {age}",
  "search.action.install": "Install",
  "search.action.check": "Check where it works",
  "search.action.open_link": "See where it works, then install",
  "search.link.title": "Install from {source}",
  "search.link.page": "A pasted link",
  "search.link.source.github": "GitHub",
  "search.link.source.git": "a git repository",
  "search.link.source.wowi": "WoWInterface",
  "search.link.source.tukui": "Tukui",
  "search.link.source.wowace": "WowAce",
  "search.link.source.url": "a download link",
  "search.chooser.title": "Install {addon} on:",
  // Under the chooser's choices, as the restore chooser's restore.keys (omad-8c50i.46).
  "search.chooser.keys": "j/k to move, Enter to choose, Esc to go back",

  "channel.stable": "stable",
  "channel.beta": "beta",
  "channel.alpha": "alpha",

  "stale.banner": "Changed since you looked: {what}. Nothing ran; here is what would happen now.",
  "stale.banner.there": "Changed since you looked: {what}. Nothing ran there; here is what would happen now.",
  "stale.expired": "that was more than a day ago",
  "stale.gone": "what you saw was cleared",
  "stale.binary_changed": "omaddons was updated since",
  "stale.input_missing": "the file it installs from is gone",
  "stale.already_applied": "it already ran",
  "stale.landed": "another change landed on {clients}",
  "stale.changed.targets": "another change landed on a client",
  "stale.changed.selection": "a newer version came out, or the change is different now",
  "stale.changed.observed": "files it would change were changed",
  "stale.changed.command": "the command is different",
  "stale.changed.unknown": "something it depends on",
  "stale.repair.targets": "the clients it touches",
  "stale.repair.selection": "what it would do",
  "stale.repair.observed": "the files this repair checks",
  "stale.repair.command": "the command",
  "stale.repair.unknown": "the repair",

  // The activity bar and the rows a change moves (design doc §2.1, §6.4; 1n2p.18).
  "activity.check": "Checking for updates",
  "activity.search": "Searching",
  "activity.changelog": "Reading the release notes",
  "activity.addon_info": "Reading about the addon",
  // A read's label (omad-8c50i.23): it heads the activity bar and fills "{label} didn't
  // finish", so it is a running phrase naming what the player sees ("your addons", "Lua
  // errors"), never a view's internal name, a ref or a client id.
  "activity.read.status": "Refreshing",
  "activity.read.scan": "Looking for clients",
  "activity.read.errors": "Reading the Lua errors",
  "activity.read.list": "Reading your addons",
  "activity.read.errors_raw": "Reading the raw details",
  "activity.read.explain": "Reading the explanation",
  "activity.read.backups": "Reading backups",
  "activity.read.backups_detail": "Reading {owner} backups",
  "activity.read.history": "Reading history",
  "activity.read.config": "Reading omaddons' settings",
  "activity.read.catalog": "Reading the catalog",
  "activity.read.addon_info": "Reading about {addon}",
  "activity.read.releases": "Listing {owner} releases",
  "activity.read.releases.any": "Listing the releases",
  "activity.read.changelog": "Reading {owner} release notes",
  // Mark as seen's label: no sheet asks about it, so it reads as it runs.
  "activity.label.dismiss": "Marking {owner} Lua errors as seen",
  // Not this update's, as it runs.
  "activity.label.reject_link": "Unlinking that change",
  // An install of a ref that names nothing a player knows (Model.installWords).
  "activity.label.install_any": "Install the addon",
  // A change's label, as the activity bar, the toast, Copy details and History's reason
  // say it (omad-8c50i.24: never assembled from literals).
  "activity.label.install": "Install {addon}",
  "activity.label.update": "Update {addon}",
  "activity.label.update_client": "Update {client}",
  "activity.label.update_all": "Update all",
  "activity.label.reinstall": "Reinstall {addon}",
  "activity.label.remove": "Remove {addon}",
  "activity.label.pin": "Pin {addon}",
  "activity.label.unpin": "Unpin {addon}",
  // An addon omaddons doesn't manage (omad-take-over-follow-ups-hh9z7.4).
  "activity.label.take_over": "Take over {addon}",
  "activity.label.leave_alone": "Leave {addon} alone",
  "activity.label.ask_again": "Ask about {addon} again",
  "activity.label.forget": "Forget {client}",
  "activity.label.undo": "Undo",
  "activity.label.repair": "Repair: {problem}",
  "activity.label.checkpoint.start": "Settings checkpoint at widget start",
  "activity.label.checkpoint.played": "Settings checkpoint after play",
  // A change asked for with no label of its own.
  "service.label.change": "This change",
  // A run that failed where the CLI said nothing of its own: its label, then why.
  "service.failed": "{label}: {why}",
  "service.failed.on": "{label} on {client}: {why}",
  "service.no_repair_report": "no repair report",
  "service.no_answer": "omaddons didn't say what it would change",
  "service.changed_meanwhile": "omaddons changed since this was asked; nothing ran",
  // What the service says when it runs nothing (omad-8c50i.23).
  "service.not_ready": "omaddons isn't ready yet",
  // A change or a scan whose answer came after the omaddons binary changed (omad-8c50i.54).
  "service.answered_late": "omaddons changed while this ran, so its answer isn't shown",
  "service.nothing_to_restore": "Nothing to restore",
  "service.choose_two": "Choose two clients or more",
  "service.nothing_to_confirm": "Nothing to confirm",
  "service.nothing_to_retry": "Nothing to try again",
  // A request the panel itself got wrong: never the player's doing; the detail goes to
  // the shell's log.
  "service.cant_run": "That didn't work: the panel asked for something it can't run",
  "activity.preview.match": "preparing",
  "activity.preview.confirm": "checking what it would do",
  "activity.preview.bind": "checking what it would repair",
  // The activity's own line while that preview runs (Service.startAction).
  "activity.preview.match.now": "Preparing…",
  "activity.preview.confirm.now": "Checking what it would do…",
  "activity.preview.bind.now": "Checking what it would repair…",
  "activity.change.one": "{verb} {addon} on {client}",
  "activity.change.client": "{verb} {n} addons on {client}",
  "activity.change.clients": "{verb} {n} addons on {m} clients",
  "activity.verb.update": "Updating",
  "activity.verb.install": "Installing",
  "activity.verb.reinstall": "Repairing",
  "activity.verb.remove": "Removing",
  "activity.verb.pin": "Pinning",
  "activity.verb.unpin": "Unpinning",
  "activity.verb.adopt": "Taking over",
  "activity.verb.edit": "Changing",
  "activity.verb.undo": "Undoing",
  "activity.verb.restore": "Restoring",
  "activity.verb.prune": "Deleting",
  "activity.verb.backup": "Backing up",
  "activity.verb.dismiss": "Marking as seen",
  "activity.verb.repair": "Repairing",
  "activity.verb.generic": "Working",
  "activity.phase.fetch": "checking",
  "activity.phase.download": "downloading",
  "activity.phase.verify": "checking files",
  "activity.phase.stage": "preparing",
  "activity.phase.commit": "installing",
  "activity.phase.commit.other": "finishing",
  "activity.phase.copy": "copying settings",
  "activity.phase.checkpoint": "backing up settings first",
  "activity.count": "({current} of {total})",
  "activity.seconds": "{s} s",
  "activity.minutes": "{m} min {s} s",
  "activity.stalled": "Still working (no news for {time})",
  "activity.next": "Next: {label}",
  "activity.busy": "Other changes wait until this one finishes.",
  "activity.cancel": "Cancel",
  "activity.cancelled": "Stopped: {label}",
  "activity.lane_full": "Too many checks and searches are waiting; try again in a moment.",
  "activity.dismiss": "Dismiss",
  "activity.undo": "Undo",
  "activity.done.updated": "Updated",
  "activity.done.installed": "Installed",
  "activity.done.removed": "Removed",
  "activity.done.pinned": "Pinned",
  "activity.done.unpinned": "Unpinned",
  "activity.done.edited": "Changed",
  "activity.done.adopted": "Taken over",
  "activity.done.generic": "Done",

  // The Updates view (design doc §2.3, §6.3; 1n2p.21).
  "updates.age.today": "out today",
  "updates.age.days": { "one": "1 day old", "other": "{n} days old" },
  "updates.age.months": { "one": "1 month old", "other": "{n} months old" },
  "updates.age.years": { "one": "1 year old", "other": "{n} years old" },
  "updates.kind.update": "update",
  "updates.kind.done": "updated",
  "updates.kind.pinned": "pinned",
  "updates.kind.blocked": "blocked",
  "updates.kind.failed": "check failed",
  "updates.kind.skipped": "skipped",
  "updates.meta.skipped": "Skipped {latest} · {version} stays until the next release",
  "updates.action.skip": "Skip this release",
  "updates.action.offer": "Offer again",
  "updates.reason.skip": "Skip {addon} {version}",
  "updates.reason.offer": "Offer {addon} {version} again",
  "updates.meta.running": "{client} is running",
  "updates.meta.pinned": "pinned at {version} · {latest} available",
  "updates.meta.blocked": "{latest} is out, but it doesn't load on {client}",
  "updates.meta.failed": "Couldn't check {source} for a new release",
  "updates.meta.auto_after": "Automatic update after {time}",
  "updates.action.update": "Update",
  "updates.action.notes": "Release notes",
  "updates.action.check": "Check again",
  "updates.update_scope": { "one": "Update 1", "other": "Update {n}" },
  "updates.update_client": "Update {client}",
  "updates.update_all": "Update all ({n})",
  "updates.filter": "Filter updates",
  "updates.count": "{shown} of {total}",
  "updates.notes.reading": "Reading the release notes…",
  "updates.notes.failed": "The release notes could not be read: {why}",
  "updates.notes.empty": "No release notes",
  "updates.notes.none": "No newer release notes",
  "updates.notes.behind": { "one": "1 release behind", "other": "{n} releases behind" },
  "updates.notes.behind_more": "{n}+ releases behind",
  "updates.notes.more": "More on {host}",

  // Notifications (1n2p.33): names and counts only, never an error's text (M3-D21).
  "toast.errors.title": "Lua errors in your last session",
  "toast.errors.title.on": "Lua errors in your last session on {clients}",
  // A `high` link's addons, by name (RG-61).
  "toast.errors.after": { "one": "after {addons}'s update", "other": "after the updates of {addons}" },
  "toast.updates.title": "Addon updates",
  "toast.updates": { "one": "1 update", "other": "{n} updates" },
  "toast.updates.on": { "one": "1 update on {clients}", "other": "{n} updates on {clients}" },
  "toast.digest.title": "After your session",
  "toast.digest.title.now": "Lua errors and addon updates",
  "toast.digest.errors": { "one": "1 new Lua error in {addons}", "other": "{n} new Lua errors in {addons}" },
  "toast.result.title": "omaddons",
  // A change whose plan sheet opened with every panel closed (omad-26vbb): its label.
  "toast.waiting": "{label} is waiting for your answer",
  "auto_update.label": "Automatic update",
  "toast.auto_update.title": "Addons updated",
  "toast.auto_update": { "one": "Updated 1 addon · Undo is in History", "other": "Updated {n} addons · Undo is in History" },
  "toast.auto_update.on": { "one": "Updated 1 addon on {clients} · Undo is in History",
    "other": "Updated {n} addons on {clients} · Undo is in History" },
  "toast.auto_update.stopped.title": "Automatic updates are off",
  "toast.auto_update.stopped": "An automatic update failed. Turn them on again in Settings.",
  "toast.auto_update.stopped.on": "An automatic update on {clients} failed. Turn them on again in Settings.",
  // A confirmation that ran nothing (previewDecision, doctorPreviewDecision): the
  // glossary's "what will happen", never its CLI words. Finding nothing to do says
  // nothing (omad-vqkd), but for a pasted list (share.paste.nothing, omad-8c50i.86).
  "decision.unknown": "omaddons didn't say what this would change; nothing ran",
  "decision.not_kept": "omaddons couldn't keep this change for you to confirm; nothing ran",
  "decision.no_offer": "omaddons couldn't offer to run exactly this; nothing ran",
  "decision.repair.more": "omaddons would change more than this repair; nothing ran",
  "decision.repair.unbound": "omaddons couldn't promise to run only what it showed; nothing ran"
}

// The words of each error and warning code `omaddons robot-docs errors` lists (design
// doc §6.2): the code to a function of the item's `details` that returns `{title,
// sentence, buttons}`, or "not met" for a code the widget can never meet. The views add
// theirs as they are rebuilt; the words guard (tests/copy.test.js) lists the codes still
// without words in its allowlist.
//
// An error's function also takes `s`, the slots Model.errorWords reads from `details`
// and the request it answered (omad-8c50i.18): `client` (the player name, §6.3), `addon`,
// `source` (GitHub, WoWInterface…, never a URL) and `github` (whether it is GitHub),
// `time` (a reset as "18:02"), `folder`, `owner`, `ownerClient`, `path` and `retryable`;
// and (omad-8c50i.19) `whose` and `whoseClient` (the addon's and the client's
// possessive), `git` (whether the ref is a git repository's), `sources` (the sources an
// ambiguous name is on, joined), `host`,
// `command` (the request's command: "undo", "backup"…) and `measured` and `limit` (a
// byte limit's sizes); and (omad-8c50i.54) `fromGh`, whether the request was Use the gh
// login (`auth github --from-gh`); and (omad-8c50i.63) `commandPath`, the request's
// whole command path ("backup restore"), whose first word `command` is. A slot can be empty, and the words never show it blank. Its buttons are the card's own
// (`retry` runs the failed change again, `rescan` scans for clients, `settings` opens the
// settings sheet, on the row its `key` names when it has one); a fix with an argv stays
// the failure's fix button.
var ERROR_WORDS = {
  "game_running": function (details, s) {
    var client = s.client || "the game"
    var reason = details.reason
    var title = reason === "loaded_toc" ? "Quit " + client + " first: " + (s.addon || "an addon it changes") + " is loaded"
      : reason === "legacy_client" ? (s.client || "This client") + " takes no changes while it runs"
      : reason === "policy_refuse" ? "Your settings allow no changes while " + client + " runs"
      : reason === "saved_variables" ? "Quit " + client + " first: settings can't be written while it runs"
      : "Quit " + client + " first"
    return {
      "title": title,
      "sentence": details.running === "unknown" ? "omaddons can't tell whether " + client + " is running, so it waits." : "",
      "buttons": []
    }
  },
  // The widget never tries a change again by itself, so the words promise no retry.
  "locked": function (details, s) {
    return { "title": "omaddons is busy", "sentence": "Another change is running. Try again in a moment.",
      "buttons": [{ "name": "retry", "text": "Try again" }] }
  },
  "network": function (details, s) {
    return { "title": s.source ? "Couldn't reach " + s.source : "Couldn't connect", "sentence": "Check the connection.",
      "buttons": s.retryable ? [{ "name": "retry", "text": "Try again" }] : [] }
  },
  "rate_limited": function (details, s) {
    var github = s.github || !s.source
    return {
      "title": (s.source || "A source") + " asked to wait",
      "sentence": (s.time ? "Try again after " + s.time + "." : "Try again later.") + (github ? " A GitHub token raises GitHub's limit." : ""),
      "buttons": github ? [{ "name": "settings", "text": "Add a GitHub token", "key": "github:state" }] : []
    }
  },
  "plan_stale": function (details, s) {
    var changed = Array.isArray(details.changed) ? details.changed : []
    var reasons = {
      "already_applied": "It already ran.",
      "expired": "That preview is more than a day old.",
      "binary_changed": "omaddons was updated since.",
      "input_missing": "The file it installs from is gone."
    }
    var sentence = reasons.hasOwnProperty(details.reason) ? reasons[details.reason]
      : changed.indexOf("targets") !== -1 ? (s.client ? "Another change landed on " + s.client + "." : "Another change landed in the meantime.")
      : changed.indexOf("selection") !== -1 ? "A newer version came out, or the change is different now."
      : changed.indexOf("observed") !== -1 ? "Files it would change were changed since."
      : "It is different now."
    return { "title": "Changed since you looked", "sentence": sentence, "buttons": [] }
  },
  "no_compatible_release": function (details, s) {
    // Its fix installs this client's own build of a catalog addon (omad-8c50i.71).
    if (s.ownBuild) {
      return { "title": (s.addon || "This addon") + " needs its own build on " + (s.client || "this client"),
        "sentence": "This build is made for other versions of the game. Install its build for " + (s.client || "this client") + " instead.",
        "buttons": [] }
    }
    var tried = Array.isArray(details.tried) && details.tried.length && details.tried[0] ? details.tried[0].code : ""
    var why = {
      "wrong_flavor": "Its newest version is built for other versions of the game.",
      "older_than_installed": "Its newest version is older than the one installed.",
      "packaging_unsupported": "Its download is packaged in a way omaddons can't install."
    }
    return {
      "title": (s.addon || "This addon") + " has no version for " + (s.client || "this client"),
      "sentence": why.hasOwnProperty(tried) ? why[tried] : "",
      "buttons": []
    }
  },
  "ownership_conflict": function (details, s) {
    return {
      "title": (s.folder || "A folder") + " belongs to " + (s.owner || "another addon"),
      "sentence": details.reason === "owned_on_shared_target"
        ? (s.ownerClient || "Another client") + " manages it in the AddOns folder the two share." : "",
      "buttons": []
    }
  },
  "unmanaged_folder": function (details, s) {
    var folder = s.folder || "A folder"
    return {
      "title": folder + " is already there",
      "sentence": details["class"] === "linked"
        ? folder + " is a link to another folder (a development copy?). Remove or rename it yourself."
        : "Installed by hand or by another addon manager.",
      "buttons": []
    }
  },
  // A client id the panel read and no longer finds; or, adding a client by its folder,
  // a folder with no client in it.
  "target_not_found": function (details, s) {
    if (typeof details.path === "string" && details.path !== "") {
      return { "title": "No game client in that folder",
        "sentence": "Choose the folder the game is installed in: the one with Wow.exe and Interface beside it, or the Battle.net folder.",
        "buttons": [] }
    }
    return {
      "title": (s.client || "That client") + " isn't on this computer any more",
      "sentence": "Its folder is gone, or the game was uninstalled.",
      "buttons": [{ "name": "rescan", "text": "Rescan clients" }]
    }
  },
  "offline": function (details, s) {
    return { "title": "omaddons is set to stay offline", "sentence": "Nothing was downloaded.", "buttons": [] }
  },
  "io": function (details, s) {
    return { "title": "Couldn't read or write a file", "sentence": s.path,
      "buttons": s.retryable ? [{ "name": "retry", "text": "Try again" }] : [] }
  },
  // omad-8c50i.19: the other codes, from §6.5.2. A fix the CLI offers as an argv stays
  // the failure's fix button (Model.fixButtons), named for what it does.
  //
  // The panel checks what it sends, so a refusal of its command line is the panel's own
  // bug (a settings value it let through, a flag this omaddons lacks).
  "usage": function (details, s) {
    // gh printing something that is no token (omad-8c50i.54): the panel asked right, and
    // it reads as gh giving none.
    if (s.fromGh) return ERROR_WORDS["auth_required"](details, s)
    return { "title": "The panel asked for something omaddons doesn't accept", "sentence": "That's a bug in the panel.", "buttons": [] }
  },
  "ref_invalid": function (details, s) {
    return { "title": "That link can't be used",
      "sentence": s.host ? "omaddons doesn't download from " + s.host + ". Download the file in your browser instead."
        : "Use an https link to GitHub, WoWInterface, Tukui or WowAce.",
      "buttons": [] }
  },
  // A pasted addon list (the Paste list sheet); `edited` and `empty` are `export`'s and
  // the panel never sends an empty list, so they say no more than the title.
  "desired_state_invalid": function (details, s) {
    var line = typeof details.line === "number" ? "Line " + details.line : ""
    var why = {
      "unknown_family": " names a game omaddons doesn't know.",
      "unknown_target_section": " names a client omaddons doesn't know.",
      "bad_value": " has a value omaddons can't use.",
      "duplicate": typeof details.other_line === "number" ? " repeats line " + details.other_line + "." : " repeats an earlier line."
    }
    return {
      "title": "That addon list can't be read",
      "sentence": details.reason === "newer_schema" ? "It was written by a newer omaddons."
        : line && why.hasOwnProperty(details.reason) ? line + why[details.reason] : "",
      "buttons": []
    }
  },
  // Adding a client by a folder that holds several; the panel names clients by id, so
  // a selector of its own never matches two.
  "target_ambiguous": function (details, s) {
    var n = Array.isArray(details.candidates) ? details.candidates.length : 0
    return { "title": "Which client?",
      "sentence": n > 1 ? (details.folder ? "That folder holds " : "That fits ") + n + " clients." : "",
      "buttons": [] }
  },
  // A restore's folder another addon owns now (the restore chooser), or a name more
  // than one source has.
  "ref_ambiguous": function (details, s) {
    var owners = Array.isArray(details.current_owners) ? details.current_owners : []
    var moved = owners.length && owners[0] && owners[0].folder && owners[0].owner
      ? owners[0].folder + " belongs to " + owners[0].owner + " now." : ""
    var name = s.addon || (typeof details.input === "string" ? details.input : "")
    return {
      "title": (name || "That name") + " could mean more than one addon",
      "sentence": moved || (s.sources ? "It's on " + s.sources + "." : ""),
      "buttons": []
    }
  },
  // By what was not found: an undo snapshot retention pruned, a backup (by its id, or
  // by a `prefix` no backup's id starts with: pruned or deleted since the panel read
  // it), an addon a backup does not hold, a change undo cannot find, or a name nothing
  // knows. `commandPath` is the command the panel ran, past its own flags
  // (omad-8c50i.63).
  "not_found": function (details, s) {
    if (details.reason === "snapshot_pruned") {
      return { "title": "This change is too old to undo", "sentence": "Its undo data was cleaned up.", "buttons": [] }
    }
    var given = function (id) { return typeof id === "string" && id !== "" }
    if (given(details.backup) || given(details.prefix)) {
      return { "title": "That backup is gone", "sentence": "", "buttons": [] }
    }
    if (s.commandPath === "backup restore") {
      // The addon the request named, else the one the details do: `addon`, or `addons`
      // when neither side holds settings of one.
      var one = Array.isArray(details.addons) && details.addons.length === 1 && given(details.addons[0]) ? details.addons[0] : ""
      var addon = s.addon || one
      return { "title": addon ? "That backup has no settings for " + addon : "That backup doesn't have that", "sentence": "", "buttons": [] }
    }
    if (s.command === "undo") {
      return { "title": "That change can't be undone", "sentence": "", "buttons": [] }
    }
    var name = s.addon || (typeof details.name === "string" ? details.name : "")
    return { "title": name ? "omaddons doesn't know " + name : "omaddons couldn't find that", "sentence": "", "buttons": [] }
  },
  "not_managed": function (details, s) {
    var name = s.addon || s.folder
    var where = s.client ? " on " + s.client : ""
    var why = {
      "unmanaged": "It was installed by hand or by another addon manager.",
      "linked": "It's a link to another folder.",
      "protected": "It belongs to the game."
    }
    return {
      "title": name ? "omaddons doesn't manage " + name + where : "omaddons doesn't manage that" + where,
      "sentence": why.hasOwnProperty(details["class"]) ? why[details["class"]] : "",
      "buttons": []
    }
  },
  "plan_not_found": function (details, s) {
    return { "title": "That preview is gone", "sentence": "Previews last a day.", "buttons": [] }
  },
  "protected_folder": function (details, s) {
    var folders = Array.isArray(details.folders) ? details.folders : []
    var folder = typeof folders[0] === "string" ? folders[0] : folders[0] && folders[0].folder ? String(folders[0].folder) : ""
    return { "title": (folder || "That folder") + " belongs to the game",
      "sentence": "omaddons never changes Blizzard's own folders.", "buttons": [] }
  },
  "case_collision": function (details, s) {
    var clash = Array.isArray(details.folders) && details.folders.length ? details.folders[0] : null
    var folder = clash && clash.folder ? String(clash.folder) : ""
    var existing = clash && clash.existing ? String(clash.existing) : ""
    return {
      "title": folder && existing ? folder + " clashes with " + existing : "Two folders' names clash",
      "sentence": "The game sees them as one folder. Rename or remove one of them.",
      "buttons": []
    }
  },
  "wrong_flavor": function (details, s) {
    // Its fix installs this client's own build: the same words as no_compatible_release's.
    if (s.ownBuild) return ERROR_WORDS.no_compatible_release(details, s)
    return { "title": (s.addon || "This addon") + " isn't built for " + (s.client || "this client"),
      "sentence": Array.isArray(details.unloaded_folders) && details.unloaded_folders.length ? "Its folders don't load on this game version." : "",
      "buttons": [] }
  },
  "unsafe_archive": function (details, s) {
    var why = {
      "parent_dir": "tries to write outside its folder", "absolute_path": "tries to write outside its folder",
      "drive_letter": "tries to write outside its folder", "symlink_escape": "tries to write outside its folder",
      "symlink": "holds a link",
      "ratio": "is far more compressed than a real addon", "size_overrun": "is larger than it says",
      "special_file": "holds something that isn't a file", "special_mode": "holds something that isn't a file",
      "unsupported_entry": "holds something that isn't a file",
      "control_character": "has a file name omaddons can't use", "not_utf8": "has a file name omaddons can't use",
      "bad_name": "has a file name omaddons can't use", "invalid_folder_name": "has a file name omaddons can't use",
      "duplicate_entry": "holds the same name twice", "duplicate_name": "holds the same name twice",
      "file_and_directory": "holds the same name twice", "case_collision": "holds the same name twice"
    }
    return {
      "title": (s.whose ? s.whose + " download" : "The download") + " looks unsafe",
      "sentence": why.hasOwnProperty(details.reason) ? "Nothing was installed: it " + why[details.reason] + "." : "Nothing was installed.",
      "buttons": []
    }
  },
  "archive_too_large": function (details, s) {
    return {
      "title": (s.whose ? s.whose + " download" : "The download") + " is too large",
      "sentence": s.measured && s.limit ? s.measured + " is over the " + s.limit + " limit." : "It's over omaddons' safety limit.",
      "buttons": []
    }
  },
  "undo_conflict": function (details, s) {
    var reasons = {
      "history_unreadable": "A newer omaddons recorded later changes.",
      "changed_since_repair": "Files this repair touched changed since.",
      "changed_since_suspension": "Files it touched changed since it stopped."
    }
    var later = Array.isArray(details.conflicting) && details.conflicting.length
    return {
      "title": details.undone_by ? "This was already undone" : "This can't be undone yet",
      "sentence": details.undone_by ? ""
        : reasons.hasOwnProperty(details.reason) ? reasons[details.reason]
        : later ? "A later change touched the same addons after it." : "",
      "buttons": []
    }
  },
  "host_blocked": function (details, s) {
    return {
      "title": s.host ? "omaddons doesn't download from " + s.host : "omaddons doesn't download from there",
      "sentence": s.git && s.host
        ? "Add " + s.host + " to the git hosts in omaddons' config to allow it."
        : "Only GitHub, WoWInterface, Tukui and WowAce are allowed.",
      "buttons": []
    }
  },
  "scope_denied": function (details, s) {
    var whose = s.whoseClient ? s.whoseClient + " " : "The client's "
    var why = {
      "marker_mismatch": whose + "folder changed during an interrupted change.",
      "addons_symlinked": whose + "AddOns folder is a link to another folder.",
      "wtf_symlinked": whose + "settings folder is a link to another folder.",
      "symlink": "A folder on the way is a link to another folder."
    }
    return { "title": "omaddons refused to write there",
      "sentence": why.hasOwnProperty(details.reason) ? why[details.reason] : "", "buttons": [] }
  },
  "state_too_new": function (details, s) {
    return {
      "title": s.client ? "A newer omaddons changed " + s.client : "A newer omaddons changed this",
      "sentence": details.reason === "journal_too_new" ? "An unfinished change was started by a newer omaddons."
        : "Update omaddons to keep managing it.",
      "buttons": []
    }
  },
  "filesystem_unsupported": function (details, s) {
    var why = {
      "wtf_is_mount_point": "Its settings folder is a separate drive. ",
      "stage_cross_mount": "omaddons' folder is on another drive. ",
      "no_rename_exchange": "This drive can't swap folders in one step. "
    }
    return {
      "title": "Settings can't be restored safely on this drive",
      "sentence": (why.hasOwnProperty(details.reason) ? why[details.reason] : "")
        + "With the game closed, copy what you need from the backup's folder.",
      "buttons": []
    }
  },
  "download_failed": function (details, s) {
    return { "title": s.addon ? "Couldn't fetch " + s.addon : "Couldn't fetch the addon",
      "sentence": "The repository may be private, or the branch is gone.", "buttons": [] }
  },
  "http_status": function (details, s) {
    var status = typeof details.status === "number" ? details.status : 0
    var source = s.source ? s.source.charAt(0).toUpperCase() + s.source.slice(1) : "The server"
    return {
      "title": source + " answered with an error",
      "sentence": status >= 500 ? "Its server had a problem. Try again later."
        : status ? "It refused the request (" + status + ")." : "",
      "buttons": s.retryable ? [{ "name": "retry", "text": "Try again" }] : []
    }
  },
  // A download, a backup's file or a saved download (the download cache).
  "hash_mismatch": function (details, s) {
    if (typeof details.backup === "string" && details.backup !== "") {
      return { "title": "That backup is damaged", "sentence": "It can't be restored.", "buttons": [] }
    }
    return {
      "title": typeof details.blob === "string" && details.blob !== "" ? "A saved download is damaged"
        : (s.whose ? s.whose + " download" : "The download") + " was damaged on the way",
      "sentence": "",
      "buttons": s.retryable ? [{ "name": "retry", "text": "Try again" }] : []
    }
  },
  "bad_archive": function (details, s) {
    return { "title": (s.whose ? s.whose + " download" : "The download") + " can't be opened",
      "sentence": "It isn't a zip omaddons can read.", "buttons": [] }
  },
  // No source the panel names is a CurseForge or Wago ref, which this build lacks.
  "source_disabled": function (details, s) {
    if (s.git) return { "title": "Git addons can't be installed here", "sentence": "This needs git installed.", "buttons": [] }
    return {
      "title": s.source ? s.source.charAt(0).toUpperCase() + s.source.slice(1) + " is turned off" : "That source is turned off",
      "sentence": s.source ? "" : "CurseForge and Wago addons aren't supported yet.",
      "buttons": []
    }
  },
  "auth_required": function (details, s) {
    // Use the gh login with no gh, or gh logged out (omad-8c50i.54): the sheet's row says
    // it, and nothing in Settings would fix it, so no button.
    if (s.fromGh) {
      return { "title": "Couldn't get a token from gh", "sentence": "gh isn't installed here, or isn't logged in to GitHub.",
        "buttons": [] }
    }
    return { "title": "The GitHub token can't be used", "sentence": "Check it in Settings.",
      "buttons": [{ "name": "settings", "text": "Open Settings", "key": "github:state" }] }
  },
  "auth_rejected": function (details, s) {
    return { "title": "GitHub rejected the token", "sentence": "It may have expired.",
      "buttons": [{ "name": "settings", "text": "Open Settings", "key": "github:state" }] }
  },
  "state_corrupt": function (details, s) {
    var config = typeof details.toml_key === "string" || /config\.toml$/.test(s.path)
    var unfinished = ["journal_unreadable", "snapshot_mismatch", "unattributed"].indexOf(details.reason) !== -1
    return {
      "title": "omaddons can't read one of its files",
      "sentence": unfinished ? "An unfinished change can't be read."
        : config && typeof details.line === "number" ? "Your config.toml has a mistake on line " + details.line + "."
        : config ? "Your config.toml has a mistake." : "",
      "buttons": []
    }
  },
  "internal": function (details, s) {
    return { "title": "omaddons hit a bug", "sentence": "Nothing more was changed.", "buttons": [] }
  },
  "online_required": function (details, s) {
    return { "title": "This check needs the internet", "sentence": "", "buttons": [] }
  },
  // Every reason the contract lists; `client_running` names the client.
  "doctor_refused": function (details, s) {
    var reasons = {
      "force_required": "This repair needs your go-ahead in a terminal",
      "client_running": "Quit " + (s.client || "the game") + " first",
      "filesystem_mismatch": "It would move files between drives",
      "too_many_actions": "It would change too much at once",
      "fixer_conflict": "Two repairs touch the same files",
      "over_budget": "It would take longer than allowed",
      "not_enabled": "This repair is off by default",
      "edited_locally": "A file it would change was edited by hand"
    }
    return { "title": reasons.hasOwnProperty(details.reason) ? reasons[details.reason] : "omaddons refused this repair",
      "sentence": "", "buttons": [] }
  },
  // Codes the panel never meets (design doc §6.5.2).
  // `backup export` writes a file, and only a terminal runs it.
  "file_exists": "not met",
  // The panel never passes `--check` or `--strict`.
  "check_failed": "not met",
  // Reserved for CurseForge (M5).
  "distribution_disabled": "not met"
}
var WARNING_WORDS = {
  // RG-31: a skipped version was passed over (an update the panel ran for one addon); the
  // CLI's fix offers that one version again.
  "release_skipped": function (details) {
    return {
      "title": "Skipped version passed over",
      "sentence": "This version is skipped on this client, so updates pass over it until a newer one comes out.",
      "buttons": [{ "name": "fix", "text": "Offer it again", "tooltip": "" }]
    }
  },
  // RG-31: a skipped version was installed because it was chosen by its number (the
  // versions page); undoing that install skips it again.
  "skip_lifted": function (details) {
    return {
      "title": "No longer skipped",
      "sentence": "You chose this version by its number, so it is installed and no longer skipped.",
      "buttons": [{ "name": "fix", "text": "Undo", "tooltip": "" }]
    }
  },
  // omad-8c50i.71: an install its client's rules refuse, made with Install anyway
  // (`--any-flavor`); the Addons row's chip says the same (installed.chip.any_flavor).
  "any_flavor": function (details) {
    return {
      "title": "Installed a version not made for this client",
      "sentence": "It may not load there. Undo removes it.",
      "buttons": []
    }
  }
}

// COPY[id] with its {slots} filled; a pair by `slots.n` (1 is "one"). A missing slot is
// empty, and an unknown id shows as itself, so a typo is seen, never thrown.
function copy(id, slots) {
  if (!COPY.hasOwnProperty(id)) return String(id)
  var s = slots && typeof slots === "object" ? slots : {}
  var entry = COPY[id]
  var template = typeof entry === "string" ? entry : (s.n === 1 ? entry.one : entry.other)
  return String(template).replace(/\{([a-z_]+)\}/g, function(whole, name) {
    var value = s.hasOwnProperty(name) ? s[name] : null
    return value === null || value === undefined ? "" : String(value)
  })
}
