/* Hydra inside the HydraFE app (libhydra_ios.a): its calls, as
 * crates/hydra-ios/src/lib.rs makes them. Written by hand: keep the two the
 * same. Every char * these return is Hydra's: copy it, then give it back to
 * hydra_string_free once. */

#ifndef HYDRA_H
#define HYDRA_H

#ifdef __cplusplus
extern "C" {
#endif

/* Start Hydra with everything it keeps under data_dir (a folder in the
 * app's Application Support), and wait until its page is served to this
 * phone. A second call while it runs answers as the first did.
 *
 * Returns UTF-8 JSON: {"url": "http://127.0.0.1:<port>/#pairing=<code>"}
 * once served, or {"error": "..."}. The app loads the url with "&app=1"
 * added. */
char *hydra_start(const char *data_dir);

/* Quit every character in order and stop Hydra; returns once it has. Safe
 * when Hydra is not running. */
void hydra_stop(void);

/* Returns UTF-8 JSON: {"running": bool, "url": "...", "characters": N}. */
char *hydra_status(void);

/* The app is leaving the screen: the system is about to freeze it. */
void hydra_asleep(void);

/* The app is on the screen again: Hydra checks its page still answers,
 * lets the text it catches up on be shown without firing what highlights
 * call for, and logs how the characters fared. */
void hydra_awake(void);

/* Hand each line Hydra writes to its standard error to log, from now. Once;
 * a second call is ignored. */
void hydra_log_to(void (*log)(const char *line));

/* Give back a string one of these returned. NULL is ignored. */
void hydra_string_free(char *s);

#ifdef __cplusplus
}
#endif

#endif /* HYDRA_H */
