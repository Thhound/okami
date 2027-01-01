use okami_cho::audio::{move_stream_to_sink, scan_mixer, set_stream_volume};
use std::{
    process::{Child, Command, Stdio},
    thread::sleep,
    time::Duration,
};

struct Silent(Child);
impl Drop for Silent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
#[ignore = "requires a running sound server, pacat and two sinks"]
fn two_silent_streams() {
    let sinks = scan_mixer().sinks;
    assert!(sinks.len() >= 2);
    let names = ["a", "b"].map(|s| format!("okami-test-{}-{s}", std::process::id()));
    let mut children = names.each_ref().map(|name| {
        Silent(
            Command::new("pacat")
                .args([
                    "--playback",
                    "--client-name",
                    name,
                    "--device",
                    &sinks[0].name,
                ])
                .stdin(Stdio::from(std::fs::File::open("/dev/zero").unwrap()))
                .spawn()
                .unwrap(),
        )
    });
    sleep(Duration::from_millis(800));
    let find = |name: &str| {
        scan_mixer()
            .streams
            .into_iter()
            .find(|s| s.app_name == name)
            .unwrap()
    };
    for i in 0..2 {
        let stream = find(&names[i]);
        assert!(children[i].0.try_wait().unwrap().is_none());
        set_stream_volume(stream.id, [25, 70][i]).unwrap();
        if i == 1 {
            move_stream_to_sink(stream.id, &sinks[i].name).unwrap();
        }
    }
    sleep(Duration::from_millis(600));
    for i in 0..2 {
        let stream = find(&names[i]);
        assert_eq!(stream.volume_pct, [25, 70][i]);
        assert_eq!(stream.sink_id, sinks[i].id);
    }
}
