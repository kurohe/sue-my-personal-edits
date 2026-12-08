## Settings (bins/sue): its pages, groups, notes, facts and tables. The
## settings themselves are named in rice.ftl.

## engine.rs

general = General
startup = Startup
sue-opens-hub-straight-into-studio = Sue opens on the Hub, or straight into the studio or tool whose pin you set there.
quitting = Quitting
language = Language
each-studio-tool-follows-sues-language = Each studio and tool follows Sue's language, or speaks one of its own.
sue = Sue
language-sue-every-studio-tool-follows = The language of Sue and of every studio and tool that follows it. System uses the system's language when Sue has it.
studios-and-tools = Studios and Tools
theme = Theme
colors = Colors
reload-from-disk = Reload from Disk
export-ellipsis = Export...
open-folder = Open Folder
performance = Performance
graphics-card = Graphics Card
dialog-places = Dialog Places
restart-sue = Restart Sue
motion = Motion
output = Output
status = Status
opening-files = Opening Files
trust = Trust
packages = Packages
updates = Updates
check-for-updates = Check for Updates
every-action-can-have-as-many = Every action can have as many shortcuts as you like: + adds one, x takes one away, and clicking one changes it.
the-hub = The Hub
system-default = System default
format = Format
abilities = Abilities
library = Library
lives-in = Lives in
what-it-does = What it does
hub-studios = Hub, Studios
hub-tools = Hub, Tools
window = Window
package = Package
version = Version
signature = Signature
no-packages-are-installed-yet-everything = No packages are installed yet. Everything above is built in.
file = File
active-profile = Active profile
hz-display-fps-animation-target = { $value } ({ $display_refresh_hz } Hz display, { $target } FPS animation target)
gpu = ({ $kind } GPU)
this-machine-has-no-gpu = { $running }. This machine has no { $wanted } GPU
restart-sue-draw-gpu = { $running }. Restart Sue to draw on the { $wanted } GPU
drawing-on = Drawing on
gpus-here = GPUs here
not-probed-in-this-run = Not probed in this run
hz-channels = { $device }, { $sample_rate } Hz, { $channels } channels{ $value }
frames = , { $frames } frames
off = Off
requested-granted-when-playback-starts = Requested; granted when playback starts
granted-by-the-os = Granted by the OS
refused-os-default-priority-applies = Refused by the OS; the default priority applies
unavailable = Unavailable: { $error }
not-running = Not running
closed-opens-when-something-plays = Closed. It opens when something plays.
stream = Stream
real-time-priority = Real-time priority
policy = Policy
unsigned-tampered-packages-are-refused = Unsigned or tampered packages are refused
unsigned-packages-are-accepted-marked-unverified = Unsigned packages are accepted and marked unverified
active-generation = Active generation
n-0-the-factory-install = 0, the factory install
rollback = Rollback
healthy-no-update-has-run-so = Healthy: no update has run, so there is nothing to roll back

## settings.rs

other = Other
press-keys-ellipsis = Press keys...
click-then-press-shortcut-put-here = Click, then press the shortcut to put here
take-this-shortcut-away = Take this shortcut away
none = None
add-another-shortcut-as-many-as = Add another shortcut for this (as many as you like)
filter-settings-ellipsis = Filter settings...
results-for = Results for "{ $filter }"
settings-reset = Reset
settings-reset-hint = Back to how Sue comes
settings-reset-page = Reset This Page
settings-reset-all = Reset All Settings
settings-reset-all-confirm = Click Again to Reset Every Setting
all-settings = All settings

applet-name = Settings
applet-summary = Everything you can change in Sue.

## engine.rs

unsaved-work = Unsaved Work
sue-keeps-work-you-have-not = Sue keeps work you have not saved by itself. The Hub lists it under Unsaved Work, to recover or discard.

## engine.rs: the pages of Settings (0.0.8)

appearance = Appearance
text-and-size = Text and Size
rounded-corners = Rounded Corners
icons = Icons
sizes-and-spacing = Sizes and Spacing
more-text-sizes = More Text Sizes
animation-details = Animation Details
display-and-performance = Display and Performance
interface = Interface
scrolling = Scrolling
sound = Sound
files = Files
saving-and-export = Saving and Export
built-in-formats = Built-in Formats
unknown-files = Unknown Files
keyboard-shortcuts = Keyboard Shortcuts
extensions = Extensions
advanced = Advanced
settings-file = Settings File
studio-or-tool = Studio or tool

## settings/keys.rs: Keyboard Shortcuts

keys-sue-key = Sue's { $name }
keys-studio-key = { $name } in { $studio }
keys-group-held-twice = { $group } ({ $count } held twice)
keys-held-twice = { $chord } also runs { $other }; a press runs only one of them.
keys-take-from = Take { $chord } from { $other }
keys-taken-notice = { $chord } is now a key of { $command }, and { $others } holds it too. Take it from one of them below.

## settings/icons.rs: Appearance, Icons
icons-note = Pick an icon pack, or swap out single icons. A pack is a folder of SVG files; anything it doesn't include falls back to Tabler.
icons-sues-own = Tabler
icons-tabler-credit = Tabler Icons by Paweł Kuna, MIT license
icons-show-sheet = Show All Icons
icons-hide-sheet = Hide Icons
icons-about = By { $author }, { $licence }, version { $version }. Has { $count } icons; { $notes } files couldn't be read.
icons-remove = Remove
icons-remove-confirm = Click Again to Remove
icons-removed = Pack removed.
icons-install-folder = Install from Folder...
icons-install-archive = Install from Archive...
icons-export = Export Tabler Icons as a Template...
icons-replace-one = Replace one icon: click it on a sheet above, or pick it here.
icons-line = Outline
icons-solid = Filled
icons-choose-svg = Choose SVG...
icons-give-back = Reset
icons-installed = Installed { $name }; { $count } files couldn't be read.
icons-exported = Icons saved to { $path }.
icons-replaced = { $name } replaced; { $count } files couldn't be read.
icons-failed = That didn't work: { $error }
icons-not-read = { $count } files in the icons you're using couldn't be read; Tabler's are used instead.

## settings/icons.rs: Appearance, Icons, as cards (P4-18)

icons-sue-about = Icons from Tabler, free and open source. 
    [one] one icon
   *[other] { $count } icons
}.
icons-files-not-read = { $count ->
    [one] 1 file couldn't be read; the Tabler icon is used instead.
   *[other] { $count } files couldn't be read; Tabler icons are used instead.
}
icons-twins-left-out = No filled version for { $names }, so Tabler's filled icon shows when they're on. Filled versions are optional.
icons-show-details = Show What Couldn't Be Read
icons-hide-details = Hide Details
icons-pack-installed = Installed { $name }.
icons-icon-replaced = { $name } replaced.
icons-in-use-not-read = { $count ->
    [one] 1 file in the icons you're using couldn't be read; the Tabler icon is used instead.
   *[other] { $count } files in the icons you're using couldn't be read; Tabler icons are used instead.
}
icons-use-hint = Use this icon set in Sue. Anything it leaves out falls back to Tabler.
icons-show-sheet-hint = Every icon in Sue as this set draws it; click one to replace it individually.
icons-remove-hint = Removes the pack from Sue. Asks to confirm first.
icons-install-folder-hint = Install an icon pack from a folder of SVG files with an icon-pack.txt.
icons-install-archive-hint = Install an icon pack from a .zip archive.
icons-export-hint = Saves every Tabler icon as an SVG in a .zip, with a manifest to fill in, as a starting point for your own pack.
icons-replace-heading = Single Icons
icons-replace-which = Icon to replace
icons-style = Outline or filled version
icons-choose-svg-hint = Choose an SVG file to use for this icon instead of the set's.
## settings.rs: the window on Sue's shared controls (P4-18)

preset-hint = Sets every setting this look holds at once. Each change can be undone.
open-page-hint = Open this page of Settings.
fold-open-hint = Show the settings in this group.
fold-close-hint = Hide the settings in this group.
filter-settings = Filter Settings
filter-settings-hint = Type a word to find the settings it names, on every page.
settings-reset-page-hint = Puts every setting on this page back to how Sue comes.
settings-reset-all-hint = Puts every setting in Sue back to how Sue comes. Asks once more first.
keys-take-from-hint = The other command lets go of the key, and this one keeps it.
# Settings, Packages: the optional downloads.
optional-downloads = Optional Downloads
parts-of-sue = Parts of Sue
packages-note = Some features need files that Sue does not ship, such as the hand tracking models of Sue Paint's Hand Scanner. They are downloaded only when you install them here or where a feature asks, each file is checked, and you can cancel or uninstall at any time.
packages-install-file = Install from a File
packages-install-file-hint = Installs a package someone shared: choose its .suepkg file. Files it names by a path are taken from the same folder.
packages-added = { $name } is being installed.
packages-file-refused = That file could not be used as a package: { $why }
packages-file-unsigned = A package from a file carries no signature, and Trust (below) accepts only signed packages. Turn "Only signed packages" off to install it.
packages-folder = Packages are kept in { $path }
