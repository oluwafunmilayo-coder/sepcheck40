# First-party licensing decision

**Decision pending.** The initial Cargo manifest declared `Apache-2.0 OR MIT`. The repository has no matching first-party license text or recorded rights-holder confirmation. The review branch removed the manifest field, and GitHub reports no detected license. Treat the historical field as evidence of prior intent. Confirm ownership and the intended grant before reinstating it or distributing a licensed release.

| Rights-holder choice | Effect | Files to prepare after approval |
| --- | --- | --- |
| MIT | Permissive grant with copyright and permission notice retention. | Full MIT text with confirmed copyright holder and year, plus `license = "MIT"` in first-party package metadata. |
| Apache-2.0 | Permissive grant with express patent terms, notice retention and conditions for modified files. | Full Apache-2.0 text, applicable notices, and corresponding first-party metadata. |
| Apache-2.0 OR MIT | Recipients may choose either grant. Both texts and appropriate notices accompany distribution. | `LICENSE-APACHE`, `LICENSE-MIT`, applicable notices, and the SPDX expression in first-party metadata. |
| Defer | Original SEPCheck40 code remains without a confirmed project-wide license for reuse and redistribution. | Keep the README and manifests explicit about the pending decision. |

Confirm the scope of the grant and the ability to license any historical contributions. Verify the package contents and dependency obligations before distributing binaries. The two standard texts are available from the [Open Source Initiative](https://opensource.org/license/mit) and the [Apache Software Foundation](https://www.apache.org/licenses/LICENSE-2.0).

The [vendored Script3 notice](../vendor/script3-sep40/LICENSE) applies to its source and test WASM. Blend's AGPL-3.0 upstream code and artifacts are fetched into the optional local test directory. This repository does not vendor them.
