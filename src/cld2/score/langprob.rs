// Langprobs: the packed up-to-three languages and probability subscript a
// scoring table gives for a hit, and their scores.
//
// Rewritten in Rust from the C++ CLD2 (cldutil.cc, cldutil.h and
// cldutil_shared.h), keeping the behavior of the functions the detector
// calls. Those files carry the following notices:
//
// cldutil.cc: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil.cc: Author: dsites@google.com (Dick Sites)
// cldutil.h: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil.h: Author: dsites@google.com (Dick Sites)
// cldutil_shared.h: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil_shared.h: Author: dsites@google.com (Dick Sites)
//
// and this license paragraph:
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::cld2::lang_script::per_script_number;
use crate::cld2::tables::ulscript::ULScript_Latin;
use crate::cld2::tables::{LG_PROB_V2, LG_PROB_V2_BACKMAP};
use crate::cld2::tote::Tote;

/// `ProcessProbV2Tote`: adds the scores of the up to three languages of a
/// langprob to `tote`.
pub(super) fn process_prob_v2_tote(probs: u32, tote: &mut Tote) {
    let prob123 = (probs & 0xff) as u8;
    for j in 0..3 {
        let top = ((probs >> (8 * (j + 1))) & 0xff) as u8;
        if top > 0 {
            tote.add(top, i32::from(lg_prob3(prob123, j)));
        }
    }
}

/// `LgProb3(LgProb2TblEntry(prob123), j)`: the score of the `j`-th
/// language (0..3) of a langprob whose probability subscript is `prob123`.
fn lg_prob3(prob123: u8, j: usize) -> u8 {
    LG_PROB_V2[usize::from(prob123) * 8 + j + 5]
}

/// `MakeLangProb`: a langprob of `lang` alone with quantized probability
/// `qprob` (0..12), using the Latin per-script number.
pub(super) fn make_lang_prob(lang: u16, qprob: usize) -> u32 {
    let pslang = u32::from(per_script_number(ULScript_Latin, lang));
    (pslang << 8) | u32::from(LG_PROB_V2_BACKMAP[qprob])
}
