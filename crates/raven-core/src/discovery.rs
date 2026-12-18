//! 局域网发现：UDP 广播「我在这」，收别人的广播维护在线表。
//!
//! 没有中心服务器：每台机器每 5 秒往广播地址喊一次自己的名字（连同头像等名片信息），
//! 收到别人的就记一行，15 秒没动静算离线；正常退出时补一条 `Bye`。

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use raven_proto::{Message, WebPeer, ANNOUNCE_SECS, DISCOVER_PORT, EXPIRE_SECS, PROTO_VERSION};
use socket2::{Domain, Protocol, Socket, Type};
use if_addrs::IfAddr;

/// 一张在线表里最多记多少台，防止被广播刷爆
const MAX_PEERS: usize = 64;
/// 收包循环的睡眠间隔
const POLL: Duration = Duration::from_millis(100);
/// 组播组：组织本地段（239/8），与广播并存——禁广播的环境（部分 AP、docker 网桥）常放行组播
const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 77, 78, 69);
/// 选中网段的单播扫描周期
const SWEEP_SECS: u64 = 60;
/// 活跃会话对端的单播名片心跳（与广播同一份名片，节奏保持一致）
const PING_SECS: u64 = 5;
/// 广播分档：在线 ≤100 台 5s / ≤500 台 10s / 更多 15s（只影响名片刷新新鲜度，不影响收发）
const TIERS: [(usize, u64); 3] = [(100, 5), (500, 10), (usize::MAX, 15)];

/// 网上一台设备（对界面而言的一个联系人）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub platform: String,
    /// 收文件的端口；传输层没接时为 0
    pub port: u16,
    pub accepting: bool,
    /// X25519 公钥（hex）；老版本广播为空，空则不加密
    pub pk: String,
    /// 内置头像编号（1..=20）；0 = 按名字首字符渲染
    pub avatar: u8,
    pub online: bool,
    /// 距上次广播多少秒
    pub seen_secs: u64,
}

/// 自己的名片，改名/改接收状态时更新
#[derive(Debug, Clone)]
struct Me {
    id: String,
    name: String,
    platform: String,
    port: u16,
    accepting: bool,
    /// X25519 公钥：随广播分发，供对方做端到端加密
    pk: String,
    /// 内置头像编号：随广播分发，对方按编号渲染同样的头像
    avatar: u8,
}

struct Seen {
    peer: Peer,
    at: Instant,
}

/// 线程与外部共享的状态；IO 之外的逻辑都放在这里，方便单测
struct Inner {
    me: Mutex<Me>,
    table: Mutex<HashMap<String, Seen>>,
    /// 宿主电脑代播的网页设备（手机浏览器接入）
    web: Mutex<Vec<WebPeer>>,
    /// 「连接网段」选中的其他网段（/24 网络号）：周期性单播扫描
    extra: Mutex<Vec<u32>>,
    /// 有新网段要立即扫一遍时置位
    sweep_due: AtomicBool,
    /// 当前广播间隔（按在线规模分档，run 线程写、peers() 读）
    announce_secs: AtomicU64,
    /// 正在聊天的对端 ip：单播名片心跳保持 5s 新鲜
    active_chat: Mutex<Option<Ipv4Addr>>,
    stop: AtomicBool,
}

#[derive(Clone)]
pub struct Discovery {
    inner: Arc<Inner>,
    /// 独立句柄：点开在线联系人时直接单播名片查询，不用等发现线程下一轮轮询
    sender: Arc<UdpSocket>,
}

impl Discovery {
    /// 当前在线对端的 IP（探段验证用：扫完看谁回了名片）
    pub fn peer_ips(&self) -> Vec<std::net::Ipv4Addr> {
        let Ok(table) = self.inner.table.lock() else {
            return Vec::new();
        };

        table
            .values()
            .filter_map(|seen| seen.peer.ip.parse().ok())
            .collect()
    }

    /// 某设备的公钥（会话公钥解析用；没有或为空返回 None）
    pub fn pk_of(&self, id: &str) -> Option<String> {
        let table = self.inner.table.lock().ok()?;
        let pk = table.get(id)?.peer.pk.clone();

        (!pk.is_empty()).then_some(pk)
    }

    /// 本机名片包（探段验证用：对选中网段单播，等对端回话）
    pub fn announce_packet(&self) -> Option<Vec<u8>> {
        announce_bytes(&self.inner)
    }

    /// 主动向某个在线对端要一次最新广播：单播一条 Query，对方收到后立刻回一张名片，
    /// 回包由发现线程照常写进在线表。返回是否成功发出。
    pub fn query_peer(&self, ip: Ipv4Addr) -> bool {
        let Some(me) = self.inner.me() else {
            return false;
        };

        send_query(&self.sender, &me.id, SocketAddr::from((ip, DISCOVER_PORT)))
    }
}

impl Inner {
    fn new(me: Me) -> Self {
        Self {
            me: Mutex::new(me),
            table: Mutex::new(HashMap::new()),
            web: Mutex::new(Vec::new()),
            extra: Mutex::new(Vec::new()),
            sweep_due: AtomicBool::new(false),
            announce_secs: AtomicU64::new(ANNOUNCE_SECS),
            active_chat: Mutex::new(None),
            stop: AtomicBool::new(false),
        }
    }

    fn me(&self) -> Option<Me> {
        self.me.lock().ok().map(|me| me.clone())
    }

    /// 记下一条广播/删掉一个离场的
    fn absorb(&self, bytes: &[u8], from: SocketAddr) {
        let Some(message) = Message::from_bytes(bytes) else {
            log::debug!("发现包解析失败，来自 {from}，{} 字节", bytes.len());
            return;
        };
        let Some(me) = self.me() else {
            return;
        };

        match message {
            Message::Announce {
                version,
                id,
                name,
                platform,
                port,
                accepting,
                web,
                pk,
                avatar,
            } => {
                let name = name.trim();

                if version != PROTO_VERSION {
                    return;
                }

                if let Ok(mut table) = self.table.lock() {
                    // 自己的广播只用来注入代播名单
                    if id != me.id && !name.is_empty() {
                        if table.len() >= MAX_PEERS && !table.contains_key(&id) {
                            return;
                        }

                        log::info!("发现邻居：{name} ({id}) 来自 {}", from.ip());
                        table.insert(
                            id.clone(),
                            Seen {
                                peer: Peer {
                                    id,
                                    name: name.to_owned(),
                                    ip: from.ip().to_string(),
                                    platform,
                                    port,
                                    accepting,
                                    pk,
                                    avatar,
                                    online: true,
                                    seen_secs: 0,
                                },
                                at: Instant::now(),
                            },
                        );
                    }

                    // 宿主代播的网页设备：记成虚拟对等，ip/端口指向宿主
                    for peer in web {
                        if peer.id == me.id || peer.name.trim().is_empty() {
                            continue;
                        }

                        log::info!(
                            "代播网页设备：{} ({}) 来自 {}",
                            peer.name.trim(),
                            peer.id,
                            from.ip()
                        );
                        table.insert(
                            peer.id.clone(),
                            Seen {
                                peer: Peer {
                                    id: peer.id,
                                    name: peer.name.trim().to_owned(),
                                    ip: from.ip().to_string(),
                                    platform: format!("web-{}", peer.device),
                                    port,
                                    accepting: true,
                                    pk: String::new(),
                                    avatar: 0,
                                    online: true,
                                    seen_secs: 0,
                                },
                                at: Instant::now(),
                            },
                        );
                    }
                }
            }
            Message::Bye { id, .. } => {
                if let Ok(mut table) = self.table.lock() {
                    table.remove(&id);
                }
            }
            // 查询只由发现线程直接回一张名片，不进在线表
            Message::Query { .. } => {}
        }
    }

    /// 当前在线表：在线的排前面，其余按名字
    fn peers(&self) -> Vec<Peer> {
        let now = Instant::now();

        let Ok(mut table) = self.table.lock() else {
            return Vec::new();
        };

        // 在线过期随广播分档放宽：人多广播慢，判定窗口等比放大
        let announce = self.announce_secs.load(Ordering::Relaxed);
        let expire = (announce * 3).max(EXPIRE_SECS);

        table.retain(|_, seen| now.duration_since(seen.at).as_secs() <= expire * 6);

        let mut peers: Vec<Peer> = table
            .values()
            .map(|seen| {
                let seen_secs = now.duration_since(seen.at).as_secs();
                let mut peer = seen.peer.clone();

                peer.seen_secs = seen_secs;
                peer.online = seen_secs <= expire;
                peer
            })
            .collect();

        peers.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.name.cmp(&b.name)));

        peers
    }
}

impl Discovery {
    /// 起一个发现线程；端口被占等错误直接返回，界面照常能用（只是看不到设备）
    pub fn start(
        id: &str,
        name: &str,
        platform: &str,
        port: u16,
        accepting: bool,
        pk: &str,
        avatar: u8,
        extra_subnets: Vec<String>,
    ) -> std::io::Result<Self> {
        let socket = bind()?;
        let sender = Arc::new(socket.try_clone()?);
        let inner = Arc::new(Inner::new(Me {
            id: id.to_owned(),
            name: name.to_owned(),
            platform: platform.to_owned(),
            port,
            accepting,
            pk: pk.to_owned(),
            avatar,
        }));

        // 「连接网段」选中项：解析成 /24 网络号喂给扫描线程
        if let Ok(mut extra) = inner.extra.lock() {
            *extra = extra_subnets.iter().filter_map(|net| crate::netscan::parse_subnet(net)).collect();
        }

        let worker = Arc::clone(&inner);

        std::thread::Builder::new()
            .name("raven-discovery".into())
            .spawn(move || run(socket, worker))?;

        Ok(Self { inner, sender })
    }

    /// 改名片：下一轮广播就带新名字
    pub fn set_name(&self, name: &str) {
        if let Ok(mut me) = self.inner.me.lock() {
            me.name = name.to_owned();
        }
    }

    /// 改头像：下一轮广播就带新编号
    pub fn set_avatar(&self, avatar: u8) {
        if let Ok(mut me) = self.inner.me.lock() {
            me.avatar = avatar;
        }
    }

    /// 暂停/恢复接收：广播里带着这个状态
    pub fn set_accepting(&self, accepting: bool) {
        if let Ok(mut me) = self.inner.me.lock() {
            me.accepting = accepting;
        }
    }

    /// 更新要代播的网页设备名单（界面层从 WebHub 取活跃项喂进来）
    pub fn set_web_peers(&self, peers: Vec<WebPeer>) {
        if let Ok(mut web) = self.inner.web.lock() {
            *web = peers;
        }
    }

    /// 更新「连接网段」选中项，并立即扫一遍新网段
    pub fn set_extra_subnets(&self, subnets: Vec<String>) {
        if let Ok(mut extra) = self.inner.extra.lock() {
            *extra = subnets.iter().filter_map(|net| crate::netscan::parse_subnet(net)).collect();
        }

        self.inner.sweep_due.store(true, Ordering::Relaxed);
    }

    /// 设置正在聊天的对端：发现线程对其单播名片心跳（None 清除）
    pub fn set_active_chat(&self, ip: Option<Ipv4Addr>) {
        if let Ok(mut chat) = self.inner.active_chat.lock() {
            if *chat != ip {
                *chat = ip;
            }
        }
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.inner.peers()
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Relaxed);
    }
}

fn bind() -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;

    // 同一台机器开两个实例做联调也要各收一份广播（BSD 需要 REUSEPORT）
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    socket.set_reuse_port(true)?;
    socket.set_broadcast(true)?;
    socket.bind(&SocketAddr::from(([0, 0, 0, 0], DISCOVER_PORT)).into())?;

    // 组播：每张真实网卡都加组；不支持组播的环境只记日志，广播照常
    let _ = socket.set_multicast_loop_v4(true);

    for (_, ip, _) in local_interfaces() {
        if crate::naming::is_lan_candidate(ip) {
            if let Err(error) = socket.join_multicast_v4(&MULTICAST_GROUP, &ip) {
                log::debug!("组播加组失败（{ip}）：{error}");
            }
        }
    }

    socket.set_nonblocking(true)?;

    Ok(socket.into())
}

/// 定向广播地址：ip 与掩码按位或。
fn directed_broadcast(ip: Ipv4Addr, mask: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) | !u32::from(mask))
}

/// 只从真实局域网网卡发定向广播；没有可用网卡时退回有限广播。
/// 组播目标始终带上：广播 + 组播双发，谁通走谁。
fn announce_targets(
    interfaces: &[(String, Ipv4Addr, Ipv4Addr)],
    port: u16,
) -> Vec<SocketAddr> {
    let mut targets: Vec<SocketAddr> = interfaces
        .iter()
        .filter(|(name, ip, _)| {
            crate::naming::is_lan_candidate(*ip) && !crate::naming::is_virtual_interface(name)
        })
        .map(|(_, ip, mask)| SocketAddr::from((directed_broadcast(*ip, *mask), port)))
        .collect();

    if targets.is_empty() {
        targets.push(SocketAddr::from((Ipv4Addr::BROADCAST, port)));
    }

    targets.push(SocketAddr::from((MULTICAST_GROUP, port)));
    targets.sort();
    targets.dedup();

    targets
}

fn local_interfaces() -> Vec<(String, Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(ipv4) => Some((interface.name, ipv4.ip, ipv4.netmask)),
            IfAddr::V6(_) => None,
        })
        .collect()
}

fn run(socket: UdpSocket, inner: Arc<Inner>) {
    let interfaces = local_interfaces();
    let targets = announce_targets(&interfaces, DISCOVER_PORT);
    log::info!("发现广播目标：{targets:?}");

    // 本机网段（精确掩码 + /24 两种口径）：来自这些地址的 announce 不用单播回名片
    let own_nets: Vec<u32> = {
        let mut nets: Vec<u32> = interfaces
            .iter()
            .filter(|(name, ip, _)| {
                crate::naming::is_lan_candidate(*ip) && !crate::naming::is_virtual_interface(name)
            })
            .flat_map(|(_, ip, mask)| {
                [u32::from(*ip) & u32::from(*mask), u32::from(*ip) & 0xFFFF_FF00]
            })
            .collect();

        nets.sort_unstable();
        nets.dedup();
        nets
    };

    let mut buffer = [0u8; 2048];
    let mut announced_at: Option<Instant> = None;
    let mut last_ping: Option<Instant> = None;
    let mut swept_at: Option<Instant> = None;
    let mut replied_at: HashMap<Ipv4Addr, Instant> = HashMap::new();

    while !inner.stop.load(Ordering::Relaxed) {
        // 在线规模分档：人多降频（只影响在线显示新鲜度，收发是点对点直连不受影响）
        let (count, interval) = {
            let n = inner.table.lock().map(|t| t.len()).unwrap_or(0);
            let secs = TIERS
                .iter()
                .find(|(limit, _)| n <= *limit)
                .map(|(_, secs)| *secs)
                .unwrap_or(ANNOUNCE_SECS);

            (n, secs)
        };

        if inner.announce_secs.load(Ordering::Relaxed) != interval {
            inner.announce_secs.store(interval, Ordering::Relaxed);
            log::info!("在线 {count} 台，广播间隔调整为 {interval}s");
        }

        let due = announced_at.is_none_or(|at| at.elapsed().as_secs() >= interval);

        if due {
            if let Some(bytes) = announce_bytes(&inner) {
                for target in &targets {
                    if let Err(error) = socket.send_to(&bytes, *target) {
                        log::debug!("发现广播发往 {target} 失败：{error}");
                    }
                }

                // 宿主自己也记一遍网页设备：ip 用本机，推送直接打自己的服务
                let own_ip = crate::naming::local_ipv4().unwrap_or(Ipv4Addr::LOCALHOST);
                inner.absorb(&bytes, SocketAddr::from((own_ip, DISCOVER_PORT)));

                announced_at = Some(Instant::now());
            }
        }

        // 「连接网段」单播扫描：新勾选立即扫，之后按周期错峰
        let sweep_now = inner.sweep_due.swap(false, Ordering::Relaxed);

        if sweep_now || swept_at.is_none_or(|at| at.elapsed().as_secs() >= SWEEP_SECS) {
            let nets = inner.extra.lock().map(|guard| guard.clone()).unwrap_or_default();

            if !nets.is_empty() {
                if let Some(bytes) = announce_bytes(&inner) {
                    let sent = sweep(&socket, &bytes, &nets);
                    log::info!("网段单播探测：{} 段 {} 包", nets.len(), sent);
                }
            }

            swept_at = Some(Instant::now());
        }

        // 活跃会话：对端单播名片心跳，双方在线状态保持 5s 新鲜（与分档无关）
        if last_ping.is_none_or(|at| at.elapsed().as_secs() >= PING_SECS) {
            let target = inner
                .active_chat
                .lock()
                .ok()
                .and_then(|guard| *guard);

            if let (Some(bytes), Some(ip)) = (announce_bytes(&inner), target) {
                let _ = socket.send_to(&bytes, SocketAddr::from((ip, DISCOVER_PORT)));
            }

            last_ping = Some(Instant::now());
        }

        loop {
            match socket.recv_from(&mut buffer) {
                Ok((len, from)) => {
                    let packet = &buffer[..len];

                    // 对端主动查询名片：立刻回一张，别等下一轮广播
                    answer_query(&socket, &inner, packet, from);
                    // 跨网段单播探测来的 announce：回一份名片，对方才知道我们也在线
                    maybe_reply(&socket, &inner, packet, from, &own_nets, &mut replied_at);
                    inner.absorb(packet, from);
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }

        std::thread::sleep(POLL);
    }

    // 主动离场，别让别人等超时
    if let Some(me) = inner.me() {
        let bytes = Message::bye(&me.id).to_bytes();

        for target in &targets {
            if let Err(error) = socket.send_to(&bytes, *target) {
                log::debug!("离场广播发往 {target} 失败：{error}");
            }
        }
    }
}

/// 组装本机名片广播包（广播与单播回复共用）
fn announce_bytes(inner: &Arc<Inner>) -> Option<Vec<u8>> {
    let me = inner.me()?;
    let web = inner.web.lock().map(|guard| guard.clone()).unwrap_or_default();

    Some(
        Message::announce_with_web(&me.id, &me.name, &me.platform, me.port, me.accepting, web)
            .with_pk(&me.pk)
            .with_avatar(me.avatar)
            .to_bytes(),
    )
}

/// 对选中网段做单播 announce 扫描；/24 一段 254 包
fn sweep(socket: &UdpSocket, bytes: &[u8], nets: &[u32]) -> usize {
    let mut sent = 0;

    for &net in nets {
        for host in 1..=254u32 {
            let ip = Ipv4Addr::from(net | host);

            if socket
                .send_to(bytes, SocketAddr::from((ip, DISCOVER_PORT)))
                .is_ok()
            {
                sent += 1;
            }
        }
    }

    sent
}

/// 单播一条名片查询给对端（主动拉取最新广播用）
fn send_query(socket: &UdpSocket, me_id: &str, target: SocketAddr) -> bool {
    let bytes = Message::query(me_id).to_bytes();

    match socket.send_to(&bytes, target) {
        Ok(_) => true,
        Err(error) => {
            log::debug!("名片查询发往 {target} 失败：{error}");
            false
        }
    }
}

/// 收到名片查询（Query）时立刻单播回一张本机名片（含代播的网页设备），
/// 让点开会话的一方马上同步到最新名字、头像与在线状态
fn answer_query(socket: &UdpSocket, inner: &Arc<Inner>, bytes: &[u8], from: SocketAddr) {
    let Some(Message::Query { version, .. }) = Message::from_bytes(bytes) else {
        return;
    };

    if version != PROTO_VERSION {
        return;
    }

    if let Some(reply) = announce_bytes(inner) {
        if let Err(error) = socket.send_to(&reply, from) {
            log::debug!("名片查询回复发往 {from} 失败：{error}");
        }
    }
}

/// 收到外网段的 announce 时回一张本机名片（按 ANNOUNCE_SECS 去抖，不刷屏）
fn maybe_reply(
    socket: &UdpSocket,
    inner: &Arc<Inner>,
    bytes: &[u8],
    from: SocketAddr,
    own_nets: &[u32],
    replied_at: &mut HashMap<Ipv4Addr, Instant>,
) {
    let Some(message) = Message::from_bytes(bytes) else {
        return;
    };

    if !matches!(message, Message::Announce { .. }) {
        return;
    }

    let ip = match from {
        SocketAddr::V4(v4) => *v4.ip(),
        SocketAddr::V6(_) => return,
    };

    // 本机网段的广播不需要回话；但活跃会话对端的单播心跳要回，对方才追得上我们的状态
    let chatting = inner
        .active_chat
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some_and(|target| target == ip);

    if own_nets.contains(&u32::from(ip)) && !chatting {
        return;
    }

    let fresh = replied_at
        .get(&ip)
        .is_none_or(|at| at.elapsed().as_secs() >= ANNOUNCE_SECS);

    if !fresh {
        return;
    }

    if let Some(reply) = announce_bytes(inner) {
        let _ = socket.send_to(&reply, SocketAddr::from((ip, DISCOVER_PORT)));
    }

    replied_at.insert(ip, Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inner() -> Inner {
        Inner::new(Me {
            id: "me".into(),
            name: "我".into(),
            platform: "windows".into(),
            port: 0,
            accepting: true,
            pk: String::new(),
            avatar: 0,
        })
    }

    fn from() -> SocketAddr {
        "192.168.1.23:53316".parse().unwrap()
    }

    #[test]
    fn announce_shows_up_online() {
        let inner = inner();
        let message = Message::announce("peer-1", "晓伟的 MacBook", "mac", 0, true);

        inner.absorb(&message.to_bytes(), from());

        let peers = inner.peers();

        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].name, "晓伟的 MacBook");
        assert_eq!(peers[0].ip, "192.168.1.23");
        assert!(peers[0].online);
    }

    #[test]
    fn self_and_wrong_version_are_ignored() {
        let inner = inner();

        inner.absorb(&Message::announce("me", "我自己", "windows", 0, true).to_bytes(), from());
        inner.absorb(&Message::bye("me").to_bytes(), from());

        assert!(inner.peers().is_empty());
    }

    #[test]
    fn announced_web_peers_become_virtual_peers() {
        let inner = inner();
        let message = Message::announce_with_web(
            "host-1",
            "客厅台式",
            "windows",
            53317,
            true,
            vec![WebPeer {
                id: "web-9".into(),
                name: "活泼小鹿".into(),
                device: "mobile".into(),
            }],
        );

        inner.absorb(&message.to_bytes(), from());

        let peers = inner.peers();
        assert_eq!(peers.len(), 2);

        let web = peers.iter().find(|peer| peer.id == "web-9").unwrap();
        assert_eq!(web.platform, "web-mobile");
        assert_eq!(web.ip, "192.168.1.23");
        assert_eq!(web.port, 53317);
        assert!(web.online);
    }

    #[test]
    fn own_announce_still_injects_web_peers() {
        let inner = inner();
        let message = Message::announce_with_web(
            "me",
            "我自己",
            "windows",
            53317,
            true,
            vec![WebPeer {
                id: "web-9".into(),
                name: "扫码的手机".into(),
                device: "pad".into(),
            }],
        );

        inner.absorb(&message.to_bytes(), from());

        let peers = inner.peers();

        assert_eq!(peers.len(), 1, "自己的条目不记，代播的记");
        assert_eq!(peers[0].id, "web-9");
        assert_eq!(peers[0].platform, "web-pad");
    }

    #[test]
    fn bye_removes_peer() {
        let inner = inner();

        inner.absorb(&Message::announce("peer-1", "手机", "android", 0, false).to_bytes(), from());
        assert_eq!(inner.peers().len(), 1);

        inner.absorb(&Message::bye("peer-1").to_bytes(), from());

        assert!(inner.peers().is_empty());
    }

    #[test]
    fn query_is_not_absorbed_as_peer() {
        let inner = inner();

        inner.absorb(&Message::query("peer-1").to_bytes(), from());

        assert!(inner.peers().is_empty());
    }

    #[test]
    fn send_query_unicasts_query_packet() {
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();

        assert!(send_query(&sender, "me", receiver.local_addr().unwrap()));

        let mut buffer = [0u8; 512];
        let (len, _) = receiver.recv_from(&mut buffer).unwrap();

        assert_eq!(
            Message::from_bytes(&buffer[..len]),
            Some(Message::query("me"))
        );
    }

    #[test]
    fn answer_query_replies_with_own_announce() {
        let state = Arc::new(inner());
        let responder = UdpSocket::bind("127.0.0.1:0").unwrap();
        let asker = UdpSocket::bind("127.0.0.1:0").unwrap();
        asker
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();

        answer_query(
            &responder,
            &state,
            &Message::query("peer-1").to_bytes(),
            asker.local_addr().unwrap(),
        );

        let mut buffer = [0u8; 512];
        let (len, _) = asker.recv_from(&mut buffer).unwrap();

        match Message::from_bytes(&buffer[..len]) {
            Some(Message::Announce { id, name, .. }) => {
                assert_eq!(id, "me");
                assert_eq!(name, "我");
            }
            other => panic!("unexpected reply: {other:?}"),
        }
    }

    #[test]
    fn stale_peer_goes_offline_then_drops() {
        let inner = inner();
        let message = Message::announce("peer-1", "旧设备", "linux", 0, true);

        inner.absorb(&message.to_bytes(), from());

        // 把时间拨回到 10 秒前：应判离线
        if let Ok(mut table) = inner.table.lock() {
            let seen = table.get_mut("peer-1").unwrap();

            seen.at = Instant::now() - Duration::from_secs(EXPIRE_SECS + 3);
        }

        let peers = inner.peers();

        assert_eq!(peers.len(), 1);
        assert!(!peers[0].online);

        // 再拨到彻底过期：整条清掉
        if let Ok(mut table) = inner.table.lock() {
            let seen = table.get_mut("peer-1").unwrap();

            seen.at = Instant::now() - Duration::from_secs(EXPIRE_SECS * 6 + 1);
        }

        assert!(inner.peers().is_empty());
    }

    #[test]
    fn online_peers_sort_first() {
        let inner = inner();

        inner.absorb(&Message::announce("old", "A 旧设备", "linux", 0, true).to_bytes(), from());
        inner.absorb(&Message::announce("new", "B 新设备", "mac", 0, true).to_bytes(), from());

        if let Ok(mut table) = inner.table.lock() {
            let seen = table.get_mut("old").unwrap();

            seen.at = Instant::now() - Duration::from_secs(EXPIRE_SECS + 1);
        }

        let peers = inner.peers();

        assert_eq!(peers[0].id, "new");
        assert!(peers[0].online);
        assert!(!peers[1].online);
    }
    #[test]
    fn directed_broadcast_matches_subnet() {
        assert_eq!(
            directed_broadcast(
                Ipv4Addr::new(192, 168, 1, 42),
                Ipv4Addr::new(255, 255, 255, 0),
            ),
            Ipv4Addr::new(192, 168, 1, 255)
        );
    }

    #[test]
    fn announce_targets_skip_virtual_interfaces() {
        let targets = announce_targets(
            &[
                ("lo0".to_owned(), Ipv4Addr::new(127, 0, 0, 1), Ipv4Addr::new(255, 0, 0, 0)),
                (
                    "utun1024".to_owned(),
                    Ipv4Addr::new(198, 18, 0, 1),
                    Ipv4Addr::new(255, 255, 255, 252),
                ),
                (
                    "awdl0".to_owned(),
                    Ipv4Addr::new(192, 168, 1, 50),
                    Ipv4Addr::new(255, 255, 255, 0),
                ),
                (
                    "en0".to_owned(),
                    Ipv4Addr::new(192, 168, 1, 100),
                    Ipv4Addr::new(255, 255, 255, 0),
                ),
            ],
            DISCOVER_PORT,
        );

        assert_eq!(
            targets,
            vec![
                "192.168.1.255:53316".parse().unwrap(),
                format!("{MULTICAST_GROUP}:53316").parse().unwrap(),
            ]
        );
    }

    #[test]
    fn announce_targets_fall_back_to_limited_broadcast() {
        assert_eq!(
            announce_targets(&[], DISCOVER_PORT),
            vec![
                format!("{MULTICAST_GROUP}:53316").parse().unwrap(),
                "255.255.255.255:53316".parse().unwrap(),
            ]
        );
    }

}
