// A tiny Xvfb compositor for the window test. Paint the private display's
// mapped windows in stacking order on request. No timer, decorations or WM.
#include <X11/Xlib.h>
#include <X11/extensions/Xcomposite.h>
#include <X11/extensions/Xfixes.h>
#include <X11/extensions/shape.h>
#include <X11/extensions/Xrender.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    Display *d = XOpenDisplay(NULL);
    if (!d || !getenv("STREAMERZ_PRIVATE_XVFB"))
        return 1;
    Window root = DefaultRootWindow(d);
    Window owner = XCreateSimpleWindow(d, root, 0, 0, 1, 1, 0, 0, 0);
    Atom atom = XInternAtom(d, "_NET_WM_CM_S0", False);
    if (XGetSelectionOwner(d, atom) != None)
        return 1;
    XSetSelectionOwner(d, atom, owner, CurrentTime);
    XCompositeRedirectSubwindows(d, root, CompositeRedirectManual);
    Window overlay = XCompositeGetOverlayWindow(d, root);
    XserverRegion empty = XFixesCreateRegion(d, NULL, 0);
    XFixesSetWindowShapeRegion(d, overlay, ShapeInput, 0, 0, empty);
    XFixesDestroyRegion(d, empty);
    XWindowAttributes attr;
    XGetWindowAttributes(d, overlay, &attr);
    Picture target = XRenderCreatePicture(d, overlay, XRenderFindVisualFormat(d, attr.visual), 0, NULL);
    do {
        Window *children, ignored;
        unsigned count;
        XQueryTree(d, root, &ignored, &ignored, &children, &count);
        for (unsigned i = 0; i < count; ++i) {
            Window w = children[i];
            if (w == overlay || !XGetWindowAttributes(d, w, &attr) ||
                attr.map_state != IsViewable || attr.class == InputOnly)
                continue;
            Pixmap pixmap = XCompositeNameWindowPixmap(d, w);
            Picture picture = XRenderCreatePicture(d, pixmap, XRenderFindVisualFormat(d, attr.visual), 0, NULL);
            XRenderComposite(d, PictOpOver, picture, None, target, 0, 0, 0, 0,
                             attr.x, attr.y, attr.width, attr.height);
            XRenderFreePicture(d, picture);
            XFreePixmap(d, pixmap);
        }
        XFree(children);
        XSync(d, False);
        puts("painted");
        fflush(stdout);
    } while (getchar() != EOF);
    XCloseDisplay(d);
}
