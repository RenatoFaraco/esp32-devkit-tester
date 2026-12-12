# dkt_report: the board's side of the @DKT1 result protocol (spec result-protocol.md).
# dkt_record.c is pure C (no IDF); dkt_report.c reads the console FIFOs through the HAL.
idf_component_register(SRCS "dkt_record.c" "dkt_report.c"
                       INCLUDE_DIRS "include"
                       PRIV_REQUIRES esp_app_format esp_hw_support hal log soc)

dkt_strict_warnings(${COMPONENT_LIB})
