// Entry points of the Rust readers in ios/native, shared with the Android app.
// Every returned string is owned by Rust: pass it to roomleft_release once.

#ifndef ROOMLEFT_CORE_H
#define ROOMLEFT_CORE_H

#include <stdint.h>

/// One account's report as the compact row the app stores, or {"error": code}.
char *_Nullable roomleft_read(const char *_Nullable id, const char *_Nullable report,
                              int64_t now_ms, int32_t offset_secs);

/// Where a limit is heading from its recorded readings, or {}.
char *_Nullable roomleft_forecast(const char *_Nullable samples, int64_t start_ms, int64_t end_ms,
                                  int64_t now_ms, int32_t offset_secs);

void roomleft_release(char *_Nullable text);

#endif
