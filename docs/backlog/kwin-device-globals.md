# KWin without the output device registry

2026-11-10

dsplr needs `kde_output_device_registry_v2` (version 21 or later). Older Plasma
6 releases publish each `kde_output_device_v2` as a global, so `dsplr backend`
reports the registry missing there. Supporting them means binding each device
global and following `wl_registry.global_remove`, tested against a KWin that
old. Which release first shipped the registry was not checked.
