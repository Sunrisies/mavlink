use log::Level;
use log4rs::{
    append::console::ConsoleAppender,
    config::{Appender, Config, Root},
    encode::pattern::PatternEncoder,
};

use log::LevelFilter;
use nu_ansi_term::Color;

struct ColorEncoder;
impl std::fmt::Debug for ColorEncoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("ColorEncoder")
    }
}

impl log4rs::encode::Encode for ColorEncoder {
    fn encode(
        &self,
        buf: &mut dyn log4rs::encode::Write,
        record: &log::Record,
    ) -> Result<(), anyhow::Error> {
        let colored_message = match record.level() {
            Level::Info => Color::Green.paint(format!(
                "INFO - {} - {} - {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.target(),
                record.args()
            )),
            Level::Error => Color::Red.paint(format!(
                "ERROR - {} - {} - {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.target(),
                record.args()
            )),
            Level::Debug => Color::Blue.paint(format!(
                "DEBUG - {} - {} - {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.target(),
                record.args()
            )),
            Level::Warn => Color::Yellow.paint(format!(
                "WARN - {} - {} - {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.target(),
                record.args()
            )),
            Level::Trace => Color::Purple.paint(format!(
                "TRACE - {} - {} - {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.target(),
                record.args()
            )),
        };

        writeln!(buf, "{}", colored_message).map_err(anyhow::Error::new)
    }
}

pub fn init_logger() {
    // 只写 stdout：systemd 部署时由 journald 接管（自带轮转/容量上限）；
    // 原先同时写 logs/log.log 属冗余双写，每条日志两次 flash 写入，嵌入式上加速磨损。
    // 开发调试时 `cargo run` 直接在终端看彩色输出即可。
    let stdout = ConsoleAppender::builder()
        .encoder(Box::new(PatternEncoder::new(
            "{l} - {d(%Y-%m-%d %H:%M:%S)} - {m}{n}",
        )))
        .encoder(Box::new(ColorEncoder))
        .build();

    let config = Config::builder()
        .appender(Appender::builder().build("stdout", Box::new(stdout)))
        .build(Root::builder().appender("stdout").build(LevelFilter::Info))
        .unwrap();

    let _handle = log4rs::init_config(config).unwrap();
}
