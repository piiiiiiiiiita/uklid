#include <stdint.h>
void uklid_begin(void);
void uklid_cancel(void);
uint64_t uklid_progress(void);
char *uklid_scan(const char *path);
char *uklid_take(uint64_t id);
#if defined(__APPLE__)
#include <TargetConditionals.h>
#if TARGET_OS_OSX
char *uklid_sdk_preview(const char *ids);
char *uklid_sdk_remove(uint64_t confirmed, int32_t (*recycle)(const char *));
char *uklid_docker_preview(const char *ids);
char *uklid_docker_remove(uint64_t confirmed);
char *uklid_brew_preview(const char *ids);
char *uklid_brew_uninstall(uint64_t confirmed);
#endif
#endif
void uklid_free(char *text);
