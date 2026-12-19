/* Optional Ctrl+Shift+F12 for a nested kiosk window without titlebar controls.
 * Request a normal close through the compositor. The client may decline it.
 * Build separately with the matching libweston headers, see spark-weston.md.
 */
#include <linux/input-event-codes.h>
#include <libweston/libweston.h>
#include <libweston/desktop.h>

static void
close_focused(struct weston_keyboard *keyboard, const struct timespec *time,
              uint32_t key, void *data)
{
    (void)time;
    (void)key;
    (void)data;
    if (!keyboard->focus)
        return;

    struct weston_surface *surface = weston_surface_get_main_surface(keyboard->focus);
    if (surface && weston_surface_is_desktop_surface(surface))
        weston_desktop_surface_close(weston_surface_get_desktop_surface(surface));
}

WL_EXPORT int
wet_module_init(struct weston_compositor *compositor, int *argc, char *argv[])
{
    (void)argc;
    (void)argv;
    return weston_compositor_add_key_binding(compositor, KEY_F12,
               MODIFIER_CTRL | MODIFIER_SHIFT, close_focused, NULL) ? 0 : -1;
}
