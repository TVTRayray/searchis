// KWin script (nested session only): put the drag source at the top-left corner and the Searchis manager
// window to its right, so the acceptance pointer can drag between known coordinates.
for (const w of workspace.windowList()) {
    if (w.caption === "searchis-drag-source") {
        w.frameGeometry = { x: 0, y: 0, width: 220, height: 140 };
    } else if (w.resourceClass === "io.searchis.desktop" || w.caption === "Searchis") {
        w.frameGeometry = { x: 240, y: 0, width: 1040, height: 780 };
    }
}
