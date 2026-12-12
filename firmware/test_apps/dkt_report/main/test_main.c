/*
 * Unity runner for the dkt_report test app. The results go to the console as Unity's own text
 * ("N Tests M Failures"); the image then stops, like the main one: a RAM app has nothing to boot.
 */
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "unity.h"

void app_main(void) {
    /* UNITY_END() prints the summary the host judges ("N Tests F Failures I Ignored"). */
    UNITY_BEGIN();
    unity_run_all_tests();
    UNITY_END();
    for (;;) {
        vTaskDelay(portMAX_DELAY);
    }
}
