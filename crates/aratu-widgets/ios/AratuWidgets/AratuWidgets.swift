import WidgetKit

@_cdecl("aratu_draw_widgets_again")
public func drawWidgetsAgain() {
    WidgetCenter.shared.reloadAllTimelines()
}
