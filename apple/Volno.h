#include <stdint.h>
void volno_begin(void);
void volno_cancel(void);
uint64_t volno_progress(void);
char *volno_scan(const char *path);
char *volno_take(uint64_t id);
#if defined(__APPLE__)
#include <TargetConditionals.h>
#if TARGET_OS_OSX
char *volno_sdk_preview(const char *ids);
char *volno_sdk_remove(uint64_t confirmed, int32_t (*recycle)(const char *));
char *volno_docker_preview(const char *ids);
char *volno_docker_remove(uint64_t confirmed);
char *volno_brew_preview(const char *ids);
char *volno_brew_uninstall(uint64_t confirmed);
#endif
#endif
void volno_free(char *text);
