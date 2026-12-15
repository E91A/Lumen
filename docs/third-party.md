# Third-party notices

The [complete notices](NOTICES.txt) come from the pinned dependencies of the two shipping binaries, their font sources, HTML character data, the 1Hosts Lite domain list and the QuickJS-NG source headers. `python tools/notices.py` regenerates the list offline after preparing the build. The Cargo lockfiles identify the packages. License files omitted by [Taffy's published crate](https://github.com/DioxusLabs/taffy/blob/d0ab9cf7344d702d2d24774d31e5237bde989c14/LICENSE), [defmt's compatibility package](https://github.com/knurling-rs/defmt/tree/719491ca3529abd07205165b9b10e4d988552bc2) and [rlsf's published crate](https://github.com/yvt/rlsf/tree/1eda84da633972157e65cb7956bd3f3e43a32528) are included under `docs/upstream` from the repository revisions in their Cargo metadata.

[QuickJS-NG](https://github.com/quickjs-ng/quickjs/releases/tag/v0.18.0) is compiled with ECMAScript Atomics disabled. Lumen supplies a freestanding C support layer, syscall interface, DOM and browser bindings. [Taffy](https://docs.rs/taffy/0.16.1/taffy/) computes page geometry. [rlsf](https://docs.rs/rlsf/0.2.3/rlsf/struct.Tlsf.html) manages the process-local memory blocks. [webpkit](https://docs.rs/webpkit/0.1.0/webpkit/) decodes WebP pixels. The GIF reader uses [weezl](https://docs.rs/weezl/0.2.1/weezl/decode/struct.Decoder.html) for LZW decompression. The network stack uses [smoltcp](https://github.com/smoltcp-rs/smoltcp), [Rustls](https://github.com/rustls/rustls) and the public root set from [webpki-roots](https://github.com/rustls/webpki-roots). See [the security model](security.md) for storage cryptography and the origin of the file hashes.

The type sources are [Inter](../assets/fonts/Inter-OFL.txt), [JetBrains Mono](../assets/fonts/JetBrainsMono-OFL.txt) and [GNU Unifont](../assets/fonts/Unifont-OFL.txt). The project includes its own SVG icons, desktop code and program artwork. Wallpaper creation and design studies are described in [design notes](design/prompts.md).

Developer tools such as QEMU, EDK II, 7-Zip, Microsoft toolchains, .NET, DiscUtils and original TinyCC test programs are obtained separately. They are excluded from the release archive. The image contains the project's own sample Windows programs compiled from [source](../samples).

## Character references

The page process uses a packed table of 2,231 [HTML names and values](https://html.spec.whatwg.org/multipage/named-characters.html) including legacy spellings. The build obtains them from `html.entities.html5` and checks them against the digest of the [Python 3.13.0 table](https://github.com/python/cpython/blob/v3.13.0/Lib/html/entities.py). The [Python license](upstream/Python-3.13-LICENSE.txt) and conversion notice are included in [NOTICES.txt](NOTICES.txt).

## Tracking protection

The [1Hosts Lite snapshot](https://github.com/badmojr/1Hosts/blob/7a4588e87bcf7e86e0b8169d391b8422bd3c5d36/Lite/domains.wildcards) is dated September 3, 2026. Its upstream SHA-256 is `6d6e4a087e501696b2996b888fd220590335b6bfc2ee375046abe74b95b45d9f`. The [bundled list](../assets/privacy/1hosts-lite.txt) contains 102,241 domain names. Its SHA-256 is `74ae2648c64ba700feabcd179b0babb97401811e215d2270f99eb29d4f6893b9`. We removed the header, empty lines and 18 names with underscores that the HTTPS client cannot resolve. Attribution and the [MPL 2.0 license](../assets/privacy/1hosts-MPL-2.0.txt) accompany the source and release. See the [upstream credits](https://badmojr.github.io/1Hosts/-data/lists/assets.txt) and [issue tracker](https://github.com/badmojr/1Hosts/issues).

The network crate compiles this list and Lumen’s supplemental service names into a read-only index. No browsing data is sent to the list publisher.

## File signatures

The [ESET Malware Indicators of Compromise](https://github.com/eset/malware-ioc/tree/1889c1d8eecdf4cf2b4e936a380d5d8ceceda281) snapshot is dated December 1, 2026. We checked the 152 `samples.sha256` files against that revision, removed blank lines, normalized the 6,187 hashes to lowercase, sorted them and removed duplicates. The [result](../assets/security/eset-sha256.txt) contains 6,158 hashes with SHA-256 `3fe242fbdb81af0be0c78e73631f589423f44d9d28f335396a7afd5dbe721d15`. The [BSD 2-Clause license](../assets/security/eset-BSD-2-Clause.txt) accompanies both the source and release. There are no malware samples in the project.

The build packs this list into 197,056 bytes. Lumen searches it locally without contacting the publisher or uploading any user file or digest.
