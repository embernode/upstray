// Loaded into KWin by placement.rs. Puts the upstray window in the bottom right
// corner of its screen, clear of panels, each time it opens.
function place(window) {
    if (window.resourceClass !== "upstray" || !window.normalWindow)
        return;
    const area = workspace.clientArea(KWin.MaximizeArea, window);
    const size = window.frameGeometry;
    const margin = 12;
    window.frameGeometry = {
        // A window as large as the area, such as a maximized one, stays inside.
        x: Math.max(area.x, area.x + area.width - size.width - margin),
        y: Math.max(area.y, area.y + area.height - size.height - margin),
        width: size.width,
        height: size.height
    };
}

workspace.windowAdded.connect(place);
workspace.windowList().forEach(place);
