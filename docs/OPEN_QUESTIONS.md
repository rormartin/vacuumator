# Open Questions and Future Work

Most initial hardware, kernel, Upstart, and Matter 1.6 RVC questions are resolved and documented in [Architecture](ARCHITECTURE.md) and [Matter 1.6 & Google Home Guide](MATTER.md). This document tracks only the remaining optional enhancements.

## Remaining Optional Enhancements

1. **`PowerSource` cluster (`0x002F`) for battery percentage in Google Home**:
   - Endpoint 1 currently implements `Identify`, `RvcRunMode`, `RvcCleanMode`, and `RvcOperationalState`.
   - Adding a `PowerSource` cluster would expose battery percentage and charging state to Google Home separately from `RvcOperationalState`.
2. **Custom Device Attestation Certificate (DAC)**:
   - `matter-service` currently uses `rs-matter`'s test `TEST_DEV_DET` (`VID=0xFFF1`, `PID=0x8001`), which requires accepting Google Home's "Uncertified device" prompt during pairing.
   - Generating a local self-signed or private PAA/PAI/DAC chain is optional for personal use.
3. **Async MiIO client inside `matter-service`**:
   - `matter-service` currently runs synchronous `MiioLocalClient` UDP calls inside its single-threaded `rs-matter` executor. Moving MiIO RPC polling to a dedicated background thread would eliminate any risk of blocking Matter sessions if `miio_client` ever stalls.
4. **Optional Web UI authentication**:
   - The embedded Web UI on port `80` currently has no HTTP Basic Auth (same as stock Valetudo on a trusted LAN). Adding optional Basic Auth can be considered if needed.

## Related Documentation

- [Architecture](ARCHITECTURE.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [Development Guide](DEVELOPMENT.md)
- [Upstream Resources](RESOURCES.md)
