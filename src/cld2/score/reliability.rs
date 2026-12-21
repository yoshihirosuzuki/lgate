// How reliable (0..100) the top language of a chunk is: by its lead over
// the second language, and by its score against the score expected for it.
//
// Rewritten in Rust from the C++ CLD2 (cldutil.cc and cldutil.h), keeping
// the behavior of the functions the detector calls. Those files carry the
// following notices:
//
// cldutil.cc: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil.cc: Author: dsites@google.com (Dick Sites)
// cldutil.h: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil.h: Author: dsites@google.com (Dick Sites)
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

/// `kMinGramCount`.
const MIN_GRAM_COUNT: i32 = 3;
/// `kMaxGramCount`.
const MAX_GRAM_COUNT: i32 = 16;

/// `ReliabilityDelta`: how reliable (0..100) a top score of `value1` over a
/// second score of `value2` is, from `gramcount` quadgrams or unigrams.
pub(super) fn reliability_delta(value1: i32, value2: i32, gramcount: i32) -> i32 {
    let max_reliability_percent = if gramcount < 8 { 12 * gramcount } else { 100 };
    let fully_reliable_thresh = ((gramcount * 5) >> 3).clamp(MIN_GRAM_COUNT, MAX_GRAM_COUNT);
    let delta = value1 - value2;
    if delta >= fully_reliable_thresh {
        return max_reliability_percent;
    }
    if delta <= 0 {
        return 0;
    }
    max_reliability_percent.min((100 * delta) / fully_reliable_thresh)
}

/// `kRatio100`.
const RATIO_100: f64 = 1.5;
/// `kRatio0`.
const RATIO_0: f64 = 4.0;

/// `ReliabilityExpected`: how reliable (0..100) a score per 1KB is, against
/// the score per 1KB expected for the language.
pub(super) fn reliability_expected(actual_score_1kb: i32, expected_score_1kb: i32) -> i32 {
    if expected_score_1kb == 0 {
        return 100;
    }
    if actual_score_1kb == 0 {
        return 0;
    }
    let (high, low) = if expected_score_1kb > actual_score_1kb {
        (expected_score_1kb, actual_score_1kb)
    } else {
        (actual_score_1kb, expected_score_1kb)
    };
    let ratio = (1.0 * f64::from(high)) / f64::from(low);
    if ratio <= RATIO_100 {
        return 100;
    }
    if ratio > RATIO_0 {
        return 0;
    }
    (100.0 * (RATIO_0 - ratio) / (RATIO_0 - RATIO_100)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reliability_delta_is_full_at_the_threshold_and_capped_for_few_grams() {
        // 20 grams: the threshold is 20 * 5 / 8 = 12.
        assert_eq!(reliability_delta(30, 18, 20), 100);
        assert_eq!(reliability_delta(30, 24, 20), 50);
        assert_eq!(reliability_delta(30, 30, 20), 0);
        // 4 grams: at most 48, threshold at least 3.
        assert_eq!(reliability_delta(10, 0, 4), 48);
        // Under the threshold: 100 * 2 / 3 = 66, capped at 48.
        assert_eq!(reliability_delta(2, 0, 4), 48);
    }

    #[test]
    fn reliability_expected_falls_from_ratio_1_5_to_4() {
        assert_eq!(reliability_expected(100, 0), 100);
        assert_eq!(reliability_expected(0, 100), 0);
        assert_eq!(reliability_expected(150, 100), 100);
        assert_eq!(reliability_expected(200, 100), 80);
        assert_eq!(reliability_expected(100, 401), 0);
    }
}
