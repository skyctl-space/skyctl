use super::super::*;
use skyctl_core::MountSiteTime;

#[test]
fn a_mount_that_cannot_report_is_sent_the_site_and_time_and_one_that_reports_only_when_they_differ() {
    assert!(auto_send_why(None).unwrap().contains("cannot report"));
    let now = 1_800_000_000.0;
    let same = MountSiteTime { latitude_deg: Some(30.0), longitude_east_deg: Some(10.0), unix_secs: Some(now as i64), utc_offset_minutes: Some(0) };
    assert_eq!(auto_send_why(Some(crate::sitetime::compare(same, Some((30.0, 10.0)), now, 0, now as i64))), None);
    let late = MountSiteTime { unix_secs: Some(now as i64 - 3600), ..same };
    assert!(auto_send_why(Some(crate::sitetime::compare(late, Some((30.0, 10.0)), now, 0, now as i64))).is_some());
}
