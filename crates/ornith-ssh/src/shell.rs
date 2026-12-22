use crate::{Connection, Error};
use russh::client::Msg;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};

pub enum Output {
    Data(Vec<u8>),
    /// The shell ended, with its exit code when the server gave one.
    Ended(Option<u32>),
}

pub struct ShellReader {
    channel: ChannelReadHalf,
    code: Option<u32>,
}

pub struct ShellWriter(ChannelWriteHalf<Msg>);

/// Opens a login shell. `first` is typed into it, when it is not empty.
pub async fn open_shell(
    connection: &Connection,
    columns: u32,
    rows: u32,
    first: &str,
) -> Result<(ShellReader, ShellWriter), Error> {
    let channel = connection.target.channel_open_session().await?;
    channel
        .request_pty(false, "xterm-256color", columns, rows, 0, 0, &[])
        .await?;
    channel.request_shell(false).await?;
    let (reader, writer) = channel.split();
    let writer = ShellWriter(writer);
    if !first.trim().is_empty() {
        writer.write(format!("{}\n", first.trim()).into_bytes()).await?;
    }
    Ok((
        ShellReader {
            channel: reader,
            code: None,
        },
        writer,
    ))
}

impl ShellReader {
    pub async fn next(&mut self) -> Output {
        loop {
            match self.channel.wait().await {
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                    return Output::Data(data.to_vec());
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => self.code = Some(exit_status),
                Some(ChannelMsg::Close) | None => return Output::Ended(self.code),
                Some(_) => {}
            }
        }
    }
}

impl ShellWriter {
    pub async fn write(&self, data: Vec<u8>) -> Result<(), Error> {
        Ok(self.0.data_bytes(data).await?)
    }
    pub async fn resize(&self, columns: u32, rows: u32) -> Result<(), Error> {
        Ok(self.0.window_change(columns, rows, 0, 0).await?)
    }
}
