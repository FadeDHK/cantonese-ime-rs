#ifndef JYUTIME_H
#define JYUTIME_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct JyutEngine JyutEngine;

JyutEngine *jyutime_create(const char *data_path, const char *user_dir);
void jyutime_destroy(JyutEngine *engine);
void jyutime_set_client_app(JyutEngine *engine, const char *app_id);

/*
 * keycode:
 *   0 = Char (use ch_utf8), 1 = Space, 2 = Return, 3 = BackSpace, 4 = Delete,
 *   5 = Escape, 6 = Tab, 7 = Up, 8 = Down, 9 = Left, 10 = Right,
 *   11 = PageUp, 12 = PageDown, 13 = Home, 14 = End
 * modifiers: 1 = shift, 2 = ctrl, 4 = alt, 8 = super
 */
char *jyutime_process_key(JyutEngine *engine, int keycode, const char *ch_utf8, int modifiers);
int jyutime_is_ascii_fast(JyutEngine *engine);
char *jyutime_get_state(JyutEngine *engine);
char *jyutime_commit_raw(JyutEngine *engine);
void jyutime_flush(JyutEngine *engine);
char *jyutime_reload_config(JyutEngine *engine);
char *jyutime_reload_custom_words(JyutEngine *engine);
char *jyutime_sync_all(JyutEngine *engine);
char *jyutime_userdb_stats(JyutEngine *engine);
char *jyutime_userdb_list(JyutEngine *engine, const char *query, int filter_bigram);
char *jyutime_userdb_remove(JyutEngine *engine, const char *raw_key);
char *jyutime_check_updates(void);
char *jyutime_select_candidate(JyutEngine *engine, size_t index);
char *jyutime_page_candidates(JyutEngine *engine, int next);
char *jyutime_caps_tap(JyutEngine *engine);
char *jyutime_clear_userdb(JyutEngine *engine);
char *jyutime_gdrive_status(JyutEngine *engine);
char *jyutime_gdrive_login(JyutEngine *engine, const char *client_id, const char *client_secret);
char *jyutime_gdrive_logout(JyutEngine *engine);
char *jyutime_shift_tap(JyutEngine *engine);
char *jyutime_reset(JyutEngine *engine);
char *jyutime_toggle_option(JyutEngine *engine, const char *opt_name);
int jyutime_sync_userdb(JyutEngine *engine);
void jyutime_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* JYUTIME_H */
