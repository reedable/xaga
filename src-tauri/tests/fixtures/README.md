# Image validation fixture

`animated.avif` was generated for Xaga with Pillow 13.0.0 using two 16×16 RGBA
frames, solid red `(255, 0, 0, 255)` and blue `(0, 0, 255, 128)`. Each lasts
200 ms, loops indefinitely, and is saved with `quality=80` and `max_threads=1`.
It exercises an `avis` sequence and a separate alpha track; it contains no
third-party artwork.

The same Pillow version generated three RGB red limit fixtures with
`quality=1`, `speed=10`, `max_threads=1`, 200 ms per frame, and infinite looping:

- `avif-too-many-frames.avif`: 257 frames of 1×1 pixels.
- `avif-too-many-pixels.avif`: 65 frames of 1024×1024 pixels.
- `avif-oversized.avif`: one 4096×4096 image.

`color-profile.avif` is an unmodified copy of
[red-at-12-oclock-with-color-profile-lossy.avif](https://github.com/link-u/avif-sample-images/blob/master/red-at-12-oclock-with-color-profile-lossy.avif).
The source repository attributes the original image to Tony Payne
<tpayne@chromium.org> and offers it under LGPL 2.1 or the BSD 2-Clause license.
This fixture is used under the BSD 2-Clause license:

Copyright Tony Payne. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
