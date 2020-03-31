<div align="center">
  <h1>Roa v0.5</h1>
  <p><strong>More ergonomic, more effective, and more powerful </strong> </p>

  <h3>
    <a href="https://github.com/Hexilee/roa/tree/master/examples">Examples</a>
    <span> | </span>
    <a href="https://github.com/Hexilee/roa/tree/master/integration">Integration Examples</a>
  </h3>
</div>

Table of Contents
=================

* [Core](#core)
   * [Lockless context](#lockless-context)
   * [Rc-less middleware](#rc-less-middleware)
   * [Out-of-the-box State](#out-of-the-box-state)
   * [Generic context storage](#generic-context-storage)
   * [Default error code](#default-error-code)
   * [Next is future](#next-is-future)
* [Extensions](#extensions)
   * [TLS support](#tls-support)
   * [Websocket support](#websocket-support)
   * [Multipart form support](#multipart-form-support)
* [Integration](#integration)
   * [Diesel](#diesel)
   * [Tokio-postgres](#tokio-postgres)
   * [Juniper](#juniper)
* [Runtime](#runtime)
   * [Async-std](#async-std)
   * [Tokio](#tokio)



## Core

### Lockless context

Locks are removed from the context now!

In version 0.4, you may access the request method like this:

```rust
let method = ctx.req().await.method.clone();
```

But now, you can just borrow it.

```rust
let method = &ctx.req.method;
```

All public fields of context can be accessed by field name. 

### Rc-less middleware

In version 0.4, both of middleware itself and context need to be boxed by Rc/Arc before they are passed to`handle` method of `Middleware` (or  `call` method of `Endpoint`).

But now, they can be passed in pure reference.

```rust
use roa::{Context, Result, Endpoint};

async fn endpoint(ctx: &mut Context) -> Result {
    unimplemented!()
}

let mut ctx = Context::fake();
endpoint.call(&mut ctx).await?;
```

### Out-of-the-box State

Now, trait `State` is just an alias for `'static + Clone + Send + Sync + Sized`, and the `app.state` will be cloned and passed by context when a request inbounds.

```rust
use roa::{App, Context, Result};

#[derive(Clone)]
struct State {
    id: i32,
}

async fn endpoint(ctx: &mut Context<State>) -> Result {
    // As Context implement Deref<Target = State> and DerefMut,
    // you can access fields straightly.
    assert_eq!(1, ctx.id);
    ctx.id = 2
    Ok(())
}

// init state with id=1
let app = App::new(State {id: 1}).end(endpoint);
```



### Generic context storage

There is an individual storage in each context, you can store or load any static data in it.

```rust
use roa::{App, Context, Result, Next};

struct Data(1);

async fn gate(ctx: &mut Context, next: Next<'_>) -> Result {
    ctx.store("id", Data(1));
    next.await
}

async fn end(ctx: &mut Context) -> Result {
    assert_eq!(1, ctx.load::<Data>("id").unwrap().0);
    Ok(())
}

let app = App::new(()).gate(gate).end(end);
```



### Global executor

Now you can access global executor by context.

```rust
use roa::{Context, Result};

async fn endpoint(ctx: &mut Context) -> Result {
    let id = ctx.spwan(async {1}).await;
    let words = ctx.spawn_blocking(|| "Hello, world!").await;
    Ok(())
}
```



### Default error code

Now all errors will be cast to `Status(500 INTERNAL SERVER ERROR)` by default, you can straightly throw unexpected errors!

```rust
use roa::{Context, Result};

async fn endpoint(ctx: &mut Context) -> Result {
    let id: usize = "1".parse()?;
    Ok(())
}
```



### Next is future

In version 0.4, you may call the next middleware by `next().await`. However, as future in rust won't be executed until you poll(await), it's more reasonable if next is a future rather than a function.

Now, you can call the next middleware by `next.await`.

```rust
use roa::{Context, Result, Next};

async fn gate(ctx: &mut Context, next: Next<'_>') -> Result {
    next.await
}
```



##  Extensions

### TLS support

Now roa supports tls, you can start a https server like this:

```rust
use roa::{App, Context};
use roa::tls::{TlsIncoming, ServerConfig, NoClientAuth, TlsListener};
use roa::tls::internal::pemfile::{certs, rsa_private_keys};
use std::fs::File;
use std::io::BufReader;
use std::error::Error;

async fn end(_ctx: &mut Context) -> roa::Result {
    Ok(())
}

#[async_std::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut config = ServerConfig::new(NoClientAuth::new());
    let mut cert_file = BufReader::new(File::open("path/to/cert.pem")?);
    let mut key_file = BufReader::new(File::open("path/to/key.pem")?);
    let cert_chain = certs(&mut cert_file).unwrap();
    let mut keys = rsa_private_keys(&mut key_file).unwrap();
    
    config.set_single_cert(cert_chain, keys.remove(0))?;
    
    let (addr, server) = App::new(()).end(end).bind_tls("127.0.0.1:0", config)?;
    println!("Server is listening on {}", addr);
    server.await?;
    Ok(())
}
```



### Websocket support

Now roa supports websocket. An echo service:

```rust
use futures::StreamExt;
use http::Method;
use log::{error, info};
use roa::cors::Cors;
use roa::logger::logger;
use roa::preload::*;
use roa::router::{allow, Router};
use roa::websocket::Websocket;
use roa::App;
use std::error::Error as StdError;

#[async_std::main]
async fn main() -> Result<(), Box<dyn StdError>> {
    pretty_env_logger::init();
    let router = Router::new().on(
        "/chat",
        allow(
            [Method::GET],
            Websocket::new(|_ctx, stream| async move {
                let (write, read) = stream.split();
                if let Err(err) = read.forward(write).await {
                    error!("forward err: {}", err);
                }
            }),
        ),
    );
    let app = App::new(())
        .gate(logger)
        .gate(Cors::new())
        .end(router.routes("/")?);
    app.listen("127.0.0.1:8000", |addr| {
        info!("Server is listening on {}", addr)
    })?
    .await?;
    Ok(())
}

```



### Multipart form support

Now roa supports multipart form. A file uploading service:

```rust
use async_std::fs::File;
use async_std::io;
use async_std::path::Path;
use futures::stream::TryStreamExt;
use futures::StreamExt;
use roa::http::StatusCode;
use roa::tcp::Listener;
use roa::router::{Router, post};
use roa::{throw, App, Context};
use roa_multipart::MultipartForm;
use std::error::Error as StdError;

async fn post_file(ctx: &mut Context) -> roa::Result {
    let mut form = ctx.form();
    while let Some(item) = form.next().await {
        let field = item?;
        match field.content_disposition() {
            None => throw!(StatusCode::BAD_REQUEST, "content disposition not set"),
            Some(content_disposition) => match content_disposition.get_filename() {
                None => continue, // ignore non-file field
                Some(filename) => {
                    let path = Path::new("./upload");
                    let mut file = File::create(path.join(filename)).await?;
                    io::copy(&mut field.into_async_read(), &mut file).await?;
                }
            },
        }
    }
    Ok(())
}

#[async_std::main]
async fn main() -> Result<(), Box<dyn StdError>> {
    let router = Router::new().on("/file", post(post_file));
    let (addr, server) = App::new(()).end(router.routes("/")?).run()?;
    server.await?;
    Ok(())
}
```



## Integration

### Diesel

The roa-diesel crate provides integration of diesel, please refer to [docs](https://docs.rs/roa-diesel) or [integration example](https://github.com/Hexilee/roa/tree/master/integration/diesel-example) for more details.

### Tokio-postgres

The roa-pg crate provides integration of tokio-postgres. A simple query service:

```rust
use roa::{App, Context, throw};
use roa::http::StatusCode;
use roa_pg::{connect, Client};
use std::sync::Arc;
use std::error::Error;
use roa::query::query_parser;
use roa::preload::*;
use async_std::task::spawn;

#[derive(Clone)]
struct State {
    pg: Arc<Client>
}

impl State {
    pub async fn new(pg_url: &str) -> Result<Self, Box<dyn Error>> {
        let (client, conn) = connect(&pg_url.parse()?).await?;
        spawn(conn);
        Ok(Self {pg: Arc::new(client)})
    }
}

async fn query(ctx: &mut Context<State>) -> roa::Result {
    let id: u32 = ctx.must_query("id")?.parse()?;
    match ctx.pg.query_opt("SELECT * FROM user WHERE id=$1", &[&id]).await? {
        Some(row) => {
            let value: String = row.get(0);
            ctx.write(value);
            Ok(())
        }
        None => throw!(StatusCode::NOT_FOUND),
    }
}

#[async_std::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let url = "postgres://fred:secret@localhost/test";
    let state = State::new(url).await?;
    App::new(state)
        .gate(query_parser)
        .end(query)
        .listen("127.0.0.1:0", |addr| {
            println!("Server is listening on {}", addr)
        })?.await?;
    Ok(())
}
```



### Juniper

The roa-juniper crate provides integration of juniper. However, you cannot get it from crates.io until juniper v0.14.3 is published.

You can preview this feature in [integration-example](https://github.com/Hexilee/roa/tree/master/integration/juniper-example).

## Runtime

### Async-std

Roa framework use async runtime and TcpStream of [async-std](https://github.com/async-rs/async-std) by default. You can disable this feature in Cargo.toml.

```toml
roa = { version = "0.5.0-rc", default-features = false}
```

### Tokio

The roa-tokio crate provides [tokio](https://github.com/tokio-rs/tokio)-based async runtime and TcpStream, you can use it like this:

```rust
use roa::http::StatusCode;
use roa::{App, Context};
use roa_tokio::{TcpIncoming, Exec};
use std::error::Error;

async fn end(_ctx: &mut Context) -> roa::Result {
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let app = App::with_exec((), Exec).end(end);
    let incoming = TcpIncoming::bind("127.0.0.1:0")?;
    println!("server is listening on {}", incoming.local_addr());
    app.accept(incoming).await?;
    Ok(())
}
```









