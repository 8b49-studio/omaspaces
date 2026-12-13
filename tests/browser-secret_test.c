/* Drives the real helper with only its three keyring calls replaced at link
 * time, so its exit codes and output framing run without a desktop bus.
 * Adapted from pingdotgg/t3code, native/browser-secret/test.c, MIT. */
#define _GNU_SOURCE
#include <libsecret/secret.h>
#include <stdlib.h>
#include <string.h>

#define main browser_secret_main
#include "../browser-secret.c"
#undef main

/* What the fake keyring answers, and which browser the helper must ask about. */
static const char *scenario, *browser;
static int asked;

GList *__wrap_secret_service_search_sync(SecretService *service, const SecretSchema *schema,
                                         GHashTable *attributes, SecretSearchFlags flags,
                                         GCancellable *cancellable, GError **error) {
    g_assert_null(service);
    g_assert_null(cancellable);
    g_assert_cmpstr(schema->name, ==, "chrome_libsecret_os_crypt_password_v2");
    g_assert_cmpint(schema->flags, ==, SECRET_SCHEMA_DONT_MATCH_NAME);
    g_assert_cmpint(flags, ==, SECRET_SEARCH_UNLOCK | SECRET_SEARCH_LOAD_SECRETS);
    g_assert_cmpuint(g_hash_table_size(attributes), ==, 1);
    g_assert_cmpstr(g_hash_table_lookup(attributes, "application"), ==, browser);
    asked++;
    if (strcmp(scenario, "missing") == 0) return NULL;
    if (strcmp(scenario, "cancelled") == 0) {
        g_set_error_literal(error, G_IO_ERROR, G_IO_ERROR_CANCELLED, "cancelled");
        return NULL;
    }
    if (strcmp(scenario, "denied") == 0) {
        g_set_error_literal(error, G_DBUS_ERROR, G_DBUS_ERROR_ACCESS_DENIED, "denied");
        return NULL;
    }
    if (strcmp(scenario, "unavailable") == 0) {
        g_set_error_literal(error, G_IO_ERROR, G_IO_ERROR_CONNECTION_CLOSED, "unavailable");
        return NULL;
    }
    return g_list_append(NULL, g_object_new(SECRET_TYPE_ITEM, NULL));
}

gboolean __wrap_secret_item_get_locked(SecretItem *item) {
    g_assert_true(SECRET_IS_ITEM(item));
    return strcmp(scenario, "locked") == 0;
}

SecretValue *__wrap_secret_item_get_secret(SecretItem *item) {
    g_assert_true(SECRET_IS_ITEM(item));
    if (strcmp(scenario, "unloaded") == 0) return NULL;
    if (strcmp(scenario, "empty") == 0) return secret_value_new("", 0, "text/plain");
    const char value[] = "secret\0with whitespace \t\r\n";
    return secret_value_new(value, sizeof(value) - 1, "application/octet-stream");
}

static void quiet_log(const gchar *domain, GLogLevelFlags level, const gchar *message, gpointer data) {
    (void)domain; (void)level; (void)message; (void)data;
}

static int run(const char *application, char *out, size_t size, size_t *length) {
    FILE *capture = fmemopen(out, size, "w");
    FILE *saved = stdout;
    char *argv[] = {"omaspaces-browser-secret", (char *) application, NULL};
    stdout = capture;
    int status = browser_secret_main(2, argv);
    fflush(stdout);
    *length = ftell(capture);
    stdout = saved;
    fclose(capture);
    return status;
}

static void expect(const char *application, const char *answer, int status, const char *value, size_t length) {
    char out[64] = {0};
    size_t written = 0;
    browser = application;
    scenario = answer;
    const int before = asked;
    const int got = run(application, out, sizeof(out), &written);
    /* A refused argument never reaches the keyring. */
    if (got != status || written != length || memcmp(out, value, length) != 0 || asked - before != (status == 64 ? 0 : 1)) {
        fprintf(stderr, "%s (%s): exit %d, %zu bytes, asked %d times\n", application, answer, got, written, asked - before);
        exit(1);
    }
}

int main(void) {
    g_log_set_default_handler(quiet_log, NULL);
    const char value[] = "secret\0with whitespace \t\r\n";
    /* Every browser the importer supports is a valid question for the keyring. */
    for (const char *const *known = applications; *known != NULL; known++) expect(*known, "found", 0, value, sizeof(value) - 1);
    /* Anything outside that catalog is refused before the keyring is asked. */
    expect("vivaldi", "found", 64, "", 0);
    expect("Chrome", "found", 64, "", 0);
    expect("chrome extra", "found", 64, "", 0);
    expect("../chrome", "found", 64, "", 0);
    expect("chrome", "empty", 2, "", 0);
    expect("chrome", "missing", 2, "", 0);
    expect("chrome", "locked", 3, "", 0);
    expect("chrome", "cancelled", 3, "", 0);
    expect("chrome", "denied", 3, "", 0);
    expect("chrome", "unavailable", 4, "", 0);
    expect("chrome", "unloaded", 4, "", 0);
    char *none[] = {"omaspaces-browser-secret", NULL};
    if (browser_secret_main(1, none) != 64) return 1;
    char *blank[] = {"omaspaces-browser-secret", "", NULL};
    if (browser_secret_main(2, blank) != 64) return 1;
    return 0;
}
