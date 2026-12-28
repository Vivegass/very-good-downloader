//! Pure quality verdict for an already downloaded benchmark candidate.

use crate::fingerprint::SAME_MIN;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FftVerdict {
    #[default]
    NotRun,
    Authentic,
    Fake,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerificationOutcome {
    OkAuthentic,
    Unverified,
    RejectedFake,
    RejectedFingerprint,
    RejectedUnreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerificationReason {
    NoReference,
    CompareFailed,
    Unreadable,
    FftError,
    FakeSpectrum,
    FingerprintMismatch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verification {
    pub outcome: VerificationOutcome,
    pub reasons: Vec<VerificationReason>,
}

/// Classify a downloaded candidate without I/O. Fake-spectrum and a measured
/// fingerprint mismatch take precedence over missing/failed checks.
pub fn classify(
    readable: bool,
    lossless: bool,
    fft: FftVerdict,
    reference_available: bool,
    similarity: Option<f32>,
) -> Verification {
    if lossless && fft == FftVerdict::Fake {
        return Verification {
            outcome: VerificationOutcome::RejectedFake,
            reasons: vec![VerificationReason::FakeSpectrum],
        };
    }
    if reference_available && similarity.is_some_and(|s| s.is_finite() && s < SAME_MIN) {
        return Verification {
            outcome: VerificationOutcome::RejectedFingerprint,
            reasons: vec![VerificationReason::FingerprintMismatch],
        };
    }
    if !readable {
        return Verification {
            outcome: VerificationOutcome::RejectedUnreadable,
            reasons: vec![VerificationReason::Unreadable],
        };
    }

    let compare_succeeded =
        reference_available && similarity.is_some_and(|s| s.is_finite() && s >= SAME_MIN);
    let mut reasons = Vec::new();
    if lossless && fft != FftVerdict::Authentic {
        reasons.push(if fft == FftVerdict::Error {
            VerificationReason::FftError
        } else {
            VerificationReason::CompareFailed
        });
    }
    if !compare_succeeded {
        reasons.push(if reference_available {
            VerificationReason::CompareFailed
        } else {
            VerificationReason::NoReference
        });
    }
    if !reasons.is_empty() {
        return Verification {
            outcome: VerificationOutcome::Unverified,
            reasons,
        };
    }
    Verification {
        outcome: VerificationOutcome::OkAuthentic,
        reasons: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_integrity_quality_matrix() {
        let checked = classify(true, false, FftVerdict::NotRun, true, Some(SAME_MIN));
        assert_eq!(checked.outcome, VerificationOutcome::OkAuthentic);
        for (similarity, expected) in [
            (None, VerificationReason::CompareFailed),
            (Some(f32::NAN), VerificationReason::CompareFailed),
            (Some(f32::INFINITY), VerificationReason::CompareFailed),
            (Some(f32::NEG_INFINITY), VerificationReason::CompareFailed),
            (Some(SAME_MIN - f32::EPSILON), VerificationReason::FingerprintMismatch),
        ] {
            let result = classify(true, true, FftVerdict::Authentic, true, similarity);
            assert!(result.reasons.contains(&expected));
        }
        assert_eq!(
            classify(true, true, FftVerdict::Error, true, Some(SAME_MIN)).reasons,
            vec![VerificationReason::FftError]
        );
        assert_eq!(
            classify(true, true, FftVerdict::Fake, true, None).outcome,
            VerificationOutcome::RejectedFake
        );
        assert_eq!(
            classify(true, true, FftVerdict::Fake, true, Some(0.1)).outcome,
            VerificationOutcome::RejectedFake,
            "fake has priority over fingerprint mismatch"
        );
        assert_eq!(
            classify(true, false, FftVerdict::NotRun, false, None).reasons,
            vec![VerificationReason::NoReference]
        );
        assert_eq!(
            classify(true, false, FftVerdict::NotRun, false, Some(0.1)).reasons,
            vec![VerificationReason::NoReference]
        );
        assert_eq!(
            classify(false, false, FftVerdict::NotRun, false, None).outcome,
            VerificationOutcome::RejectedUnreadable
        );
    }

    #[test]
    fn bench_integrity_quality_lossy_skips_fft() {
        assert_eq!(
            classify(true, false, FftVerdict::Error, true, Some(SAME_MIN)).outcome,
            VerificationOutcome::OkAuthentic
        );
        assert_eq!(
            classify(true, false, FftVerdict::NotRun, false, None).outcome,
            VerificationOutcome::Unverified
        );
        assert_eq!(
            classify(true, true, FftVerdict::Authentic, false, Some(SAME_MIN)).outcome,
            VerificationOutcome::Unverified
        );
    }

    #[test]
    fn bench_integrity_quality_applies_record_and_renders_outputs() {
        let track = crate::music::Track::default();
        let mut unverified = crate::bench::BenchRecord::new(&track, 1, "hires");
        unverified.downloaded_file = true;
        unverified.reference_available = Some(false);
        unverified.t_total_active_ms = 100;
        unverified.download_mbps = Some(999.0);
        let verdict = classify(true, false, FftVerdict::NotRun, false, None);
        crate::bench::apply_verification(&mut unverified, verdict, None);
        assert_eq!(unverified.outcome, crate::bench::OUT_UNVERIFIED);
        assert_eq!(
            unverified.verification_state,
            crate::bench::VerificationState::Unverified
        );
        assert!(crate::bench::short_result(&unverified).contains(crate::i18n::tr("не проверено", "unverified")));
        assert!(crate::bench::short_result(&unverified).contains(crate::i18n::tr("эталона нет", "no reference")));

        let mut unreadable = crate::bench::BenchRecord::new(&track, 2, "hires");
        unreadable.downloaded_file = true;
        unreadable.reference_available = Some(true);
        unreadable.t_total_active_ms = 200;
        let verdict = classify(false, false, FftVerdict::NotRun, true, None);
        crate::bench::apply_verification(&mut unreadable, verdict, None);
        assert_eq!(unreadable.outcome, crate::bench::OUT_UNREADABLE);
        assert_eq!(
            unreadable.verification_state,
            crate::bench::VerificationState::Rejected
        );

        let mut confirmed = crate::bench::BenchRecord::new(&track, 3, "hires");
        confirmed.downloaded_file = true;
        confirmed.reference_available = Some(true);
        confirmed.t_total_active_ms = 10_000;
        confirmed.download_mbps = Some(10.0);
        let verdict = classify(true, false, FftVerdict::NotRun, true, Some(SAME_MIN));
        crate::bench::apply_verification(&mut confirmed, verdict, Some(SAME_MIN));

        let records = [unverified, unreadable, confirmed];
        let summary = crate::bench::summarize(
            &records,
            &Default::default(),
            "fixture",
            crate::bench::BenchFormat::Flac,
            3,
        );
        let json = serde_json::to_string(&summary).unwrap();
        let markdown = crate::bench::render_markdown(&summary, &records);
        assert!(json.contains(r#""unverified":1"#));
        assert!(markdown.contains(crate::i18n::tr("- Загружено: 3\n- Подтверждено: 1\n- Не проверено: 1", "- Downloaded: 3\n- Confirmed: 1\n- Unverified: 1")));
        assert!(
            markdown.contains("| hires | 1 (33.3) | 3 | 1 | 2 | 1 |"),
            "{markdown}"
        );
        let hires = summary["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["source"] == "hires")
            .unwrap();
        assert_eq!(hires["p50_total_active_ms"], 10_000.0);
        assert_eq!(hires["median_download_mbps"], 10.0);
        assert!((hires["score"].as_f64().unwrap() - 1.0 / 30.0).abs() < 0.0001);
    }
}
