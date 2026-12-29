//! The robot that a user or `safePush.cmd` names: its id, or the URL of its page

/// The length of an id, a UUID with its dashes
const ID_LENGTH: usize = 36;

/// The id of the robot `target` names: the id itself, or the one in a URL of the web UI
/// (`https://patronus.labs.jb.gg/robot/<id>`)
///
/// # Errors
/// What is wrong with it, for the user
pub fn robot_id(target: &str) -> Result<String, String> {
  target
    .split(['/', '?', '#', '='])
    .find(|part| is_id(part))
    .map(str::to_ascii_lowercase)
    .ok_or_else(|| format!("Not a Patronus robot: {target}. Name it by its id or by the URL of its page"))
}

fn is_id(part: &str) -> bool {
  part.len() == ID_LENGTH
    && part.chars().enumerate().all(|(index, c)| match index {
      8 | 13 | 18 | 23 => c == '-',
      _ => c.is_ascii_hexdigit(),
    })
}
