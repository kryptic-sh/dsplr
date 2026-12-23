# Add a Miri job for the `wlr` dispatcher's decoding

2026-11-10

`wlr::connection::tests` passed under Miri locally (2026-11-10), and Miri caught
the old bug's shape (a slice built from a reference to the first slot).
`dispatch` itself needs a loaded libwayland, so only e2e covers it. The job
takes seconds plus a nightly toolchain, as crcbl's weekly `miri` job does.
