pragma Singleton
import QtQuick
import Quickshell

// DankMaterialShell's design tokens, mirrored from dank-qml-common
// (DankCommon/Common/Style.qml) so this installer reads as part of the DMS
// session it runs in. Names follow DMS's own property names (the *Text
// spellings, not `on<Capital>`, which QML parses as signal handlers).
//
// DMS derives its real colours from the wallpaper via matugen at runtime;
// the values below are its stock dark fallbacks, the right baseline for an
// installer that runs before any of that is configured. To follow a live
// DMS session, point this one file at DMS's exported colours: every call
// site already goes through it.
QtObject {
    // TUNA_HIGH_CONTRAST=1: the same Material 3 roles, black surfaces, text at
    // 7:1 or more, and outlines where two surfaces are too close to tell apart.
    readonly property bool highContrast: Quickshell.env("TUNA_HIGH_CONTRAST") === "1"
    readonly property real edgeWidth: highContrast ? outlineWidth : 0

    // TUNA_TEXT_SCALE=1.5: larger type, from 1 to 2. Unset or not a positive
    // number means 1. What holds text grows with it.
    readonly property real textScale: {
        const value = Number(Quickshell.env("TUNA_TEXT_SCALE"))
        return value > 0 ? Math.min(2, Math.max(1, value)) : 1
    }
    function scaled(size) { return Math.round(size * textScale) }

    // ── Surfaces (Style.qml stock dark / high contrast) ────────────────────────────────────
    property color surface: highContrast ? "#000000" : "#141218"
    property color surfaceDim: highContrast ? "#000000" : "#141218"
    property color surfaceBright: highContrast ? "#48464c" : "#3b383e"
    property color surfaceContainerLowest: highContrast ? "#000000" : "#0f0d13"
    property color surfaceContainerLow: highContrast ? "#0f0e11" : "#1d1b20"
    property color surfaceContainer: highContrast ? "#151417" : "#211f24"
    property color surfaceContainerHigh: highContrast ? "#1d1b20" : "#2b292f"
    property color surfaceContainerHighest: highContrast ? "#6a6672" : "#36343b"
    property color surfaceVariant: highContrast ? "#47444c" : "#49454e"

    // ── Content ─────────────────────────────────────────────────────────────
    property color surfaceText: highContrast ? "#ffffff" : "#e6e0e9"
    property color surfaceVariantText: highContrast ? "#f4eff7" : "#cac4cf"
    property color outline: highContrast ? "#f4eff7" : "#948f99"
    property color outlineVariant: highContrast ? "#cac4cf" : "#49454f"

    // ── Semantic ────────────────────────────────────────────────────────────
    property color primary: highContrast ? "#eaddff" : "#D0BCFF"
    property color primaryText: highContrast ? "#000000" : "#381E72"
    property color primaryContainer: highContrast ? "#d0bcff" : "#4F378B"
    property color primaryContainerText: highContrast ? "#000000" : "#EADDFF"
    property color secondary: highContrast ? "#e8def8" : "#CCC2DC"
    property color error: highContrast ? "#ffdad6" : "#F2B8B5"
    property color errorText: highContrast ? "#000000" : "#601410"
    property color warning: highContrast ? "#ffc266" : "#FF9800"
    property color success: highContrast ? "#8ce990" : "#4CAF50"

    // The radio mark and focus ring of a selected row. In high contrast the
    // row is light, so `primary` would not show on it.
    readonly property color selectionMark: highContrast ? primaryContainerText : primary

    // State layers (Style.stateLayer*)
    readonly property real stateLayerHover: 0.08
    readonly property real stateLayerFocus: 0.10
    readonly property real stateLayerPressed: 0.10
    function withAlpha(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }
    readonly property color surfaceText38: withAlpha(surfaceText, highContrast ? 0.6 : 0.38)
    readonly property color surfaceText12: withAlpha(surfaceText, highContrast ? 0.24 : 0.12)

    // ── Metrics (Style.qml) ─────────────────────────────────────────────────
    readonly property real spacingXXS: 2
    readonly property real spacingXS: 4
    readonly property real spacingS: 8
    readonly property real spacingM: 12
    readonly property real spacingL: 16
    readonly property real spacingXL: 24

    readonly property real cornerRadiusXS: 4
    readonly property real cornerRadiusS: 8
    readonly property real cornerRadiusM: 12
    readonly property real cornerRadiusL: 16
    readonly property real cornerRadiusXL: 28
    readonly property real cornerRadius: cornerRadiusM
    readonly property real groupedListInnerRadius: cornerRadiusXS
    readonly property real groupedListOuterRadius: cornerRadiusL
    readonly property real groupedListGap: spacingXXS

    readonly property real iconSize: 24
    readonly property real iconButtonSize: 40
    readonly property real listItemHeight: scaled(56)
    readonly property real buttonHeightXS: scaled(32)
    readonly property real buttonHeightS: scaled(40)
    readonly property real buttonHeightM: scaled(56)
    readonly property real buttonMinWidth: scaled(58)
    readonly property real fieldHeight: scaled(42)
    readonly property real outlineWidth: 1
    readonly property real outlineWidthFocused: highContrast ? 3 : 2
    readonly property real focusRingWidth: highContrast ? 3 : 1.5
    readonly property real focusRingOffset: highContrast ? 6 : 3
    readonly property real pressScale: 0.98

    // ── Type (Style.fontFamily / monoFontFamily; DMS's Fonts.sans/mono) ─────
    // Google Sans Flex is DMS's default UI face; the Flatpak bundles Inter as
    // the fallback so a runner without DMS's fonts renders the same
    // hierarchy. Fira Code is DMS's mono face; JetBrains Mono the fallback.
    readonly property string fontFamily: "Google Sans Flex, Inter, sans-serif"
    readonly property string monoFontFamily: "Fira Code, JetBrains Mono, monospace"
    readonly property int fontSizeSmall: scaled(12)
    readonly property int fontSizeMedium: scaled(14)
    readonly property int fontSizeLarge: scaled(16)
    readonly property int fontSizeXLarge: scaled(20)
    readonly property int fontSizeXXLarge: scaled(28)
    readonly property int fontSizeDisplay: scaled(36)
    readonly property int fontWeightMedium: Font.Medium
    readonly property int fontWeightBold: Font.Bold

    // ── Motion (Appearance.anim) ────────────────────────────────────────────
    // DESIGN.md "Quality floor": every animation is gated on TUNA_REDUCED_MOTION=1
    // (Dux: Theme.reduceMotion). All durations go through here, so 0 = no motion.
    readonly property bool reduceMotion: Quickshell.env("TUNA_REDUCED_MOTION") === "1"
    readonly property int shortDuration: reduceMotion ? 0 : 150
    readonly property int mediumDuration: reduceMotion ? 0 : 300
    readonly property int longDuration: reduceMotion ? 0 : 500
    readonly property int standardEasing: Easing.OutCubic
    readonly property var standardCurve: [0.2, 0, 0, 1, 1, 1]
    readonly property var expressiveEffectsCurve: [0.34, 0.8, 0.34, 1, 1, 1]
}
