# Roa Cookbook

## [Basic](#middleware)

* [Middleware](#middleware)
  * [Cascading](#cascading)
  * [Kinds of Middlewares](#kinds-of-middlewares)
  * [Error Handling](#error-handling)
* [Application](#application)
  * [Register Middlewares](#register-middlewares)
  * [Run](#run)
  * [Graceful Shutdown](#graceful-shutdown)
* [Context](#context)
  * [Storage](#storage)
  * [State](#state)
* [Body](#body)
* [Header](#header)
* [Query](#query)
* [Router](#router)
  * [Configure router](#configure-router)
  * [Dynamic path](#dynamic-path)
  * [Nested router](#nested-router)
* [Authentication](#authentication)
  * [Cookie](#cookie)
  * [JWT](#jwt)
* [Database](#database)
  * [diesel](#diesel)
  * [sled](#sled)
* [API](#api)
  * [Restful](#restful)
  * [GraphQL](#graphql)
* [Other Useful Extensions](#other-useful-extensions)
  * [Compress](#compress)
  * [Logger](#logger)
  * [CORS](#cors)
  * [Forward](#forward)
* [Protocol](#protocol)
  * [Websocket](#websocket)
  * [HTTPS](#https)

## [Advanced](#context)

* [Context](#context-1)
  * [Deadlock](#deadlock)
  * [Deref Body](#deref-body)
* [Router](#router-1)
  * [Match Priority](#match-priority)
  * [Stateful Endpoint](#stateful-endpoint)
* [Body](#body-1)
  * [Writing Performance](#writing-performance)
* [Runtime](#runtime)





## Basic

### Middleware
All code runs in middlewares.

#### Cascading
Like koajs, middleware suspends and passes control to "downstream" by invoking `next().await`.Then control flows back "upstream" when `next().await` returns.

The following example responds with "Hello World", however first the request flows through the x-response-time and logging middleware to mark when the request started, then continue to yield control through the response middleware. When a middleware invokes next() the function suspends and passes control to the next middleware defined.
After there are no more middleware to execute downstream, the stack will unwind and each middleware is resumed to perform its upstream behaviour.

```rust
use roa::core::App;
use roa::preload::*;
use log::info;
use std::error::Error as StdError;
use std::time::Instant;

#[async_std::main]
async fn main() -> Result<(), Box<dyn StdError>> {
    let mut app = App::new(());
    // logger
    app.gate_fn(|ctx, next| async move {
      next().await?;
      let rt = ctx.resp().await.must_get("x-response-time")?.to_owned();
      info!("{} {} - {}", ctx.method().await, ctx.uri().await, rt);
      Ok(())
    });

    // x-response-time
    app.gate_fn(|mut ctx, next| async move {
        let start = Instant::now();
        next().await?;
        let ms = start.elapsed().as_millis();
        ctx.resp_mut().await.insert("x-response-time", format!("{}ms", ms))?;
        Ok(())
    });

    // response
    app.end(|mut ctx| async move {
        ctx.write_text("Hello, World").await
    });

    app.listen("127.0.0.1:8000", |addr| {
        info!("Server is listening on {}", addr)
    })?
    .await?;
    Ok(())
}
```

#### Kinds of Middlewares

There are two kinds of middlewares, the one is functional middlewares, the another is trait middlewares.

-  **Normal Functional Middlewares**

A normal functional middleware is an object implements `Fn` trait:

```rust
use roa::core::{Context, Next, Result, State, Middleware};
use std::future::Future;

fn is_normal<S, F>(
    middleware: impl 'static + Send + Sync + Fn(Context<S>, Next) -> F
) -> impl Middleware<S>
where S: State,
      F: 'static + Send + Future<Output=Result> 
{
    middleware
}

is_normal(|_ctx: Context<()>, next| next());
```

Both of function pointers and closures are middlewares:

```rust
use roa::core::{Middleware, Context, Next, Result, State};

fn is_middleware<S: State>(_: impl Middleware<S>) {}

async fn function_ptr(_ctx: Context<()>, next: Next) -> Result {
    next().await
}

// capture a variable to avoid matching lambda as function pointer.
let x = 0;
// moving is necessary to confirm closure is static.
let closure = move |ctx: Context<()>, next: Next| async move {
    let x = x;
    next().await
};

is_middleware(function_ptr);
is_middleware(closure);
```

- **Endpoints**

Another kind of functional middlewares is endpoints,
whose type is `fn<S, F>(Context<S>) -> F where F: 'static + Send + Future<Output=Result>`.

Endpoints never invoke next middleware.

```rust
use roa::core::{Middleware, Context, Result, State};
use std::future::Future;

fn is_middleware<S: State>(_: impl Middleware<S>) {}

async fn endpoint(_: Context<()>) -> Result {
    Ok(())
}
// `fn(Context<()>) -> impl 'static + Send + Future<Output=Result>` is a function pointer
// which returns value of a existential type.
//
// `fn<F>(Context<()>) -> F where F: 'static + Send + Future<Output=Result>` is a template.
//
// They are different!
//
// is_middleware(endpoint); compile fails!

fn to_middleware<F>(middleware: fn(Context<()>) -> F) -> impl Middleware<()>
where F: 'static + Send + Future<Output=Result> {
    middleware
}

is_middleware(to_middleware(endpoint))
```

- **Trait Middlewares**

A trait middleware is an object implementing trait `Middleware`.

```rust
use roa::core::{State, Middleware, async_trait, Context, Next, Result};
use async_std::sync::Arc;
use std::time::Instant;

fn is_middleware(_: impl Middleware<()>) {}

struct Logger;

#[async_trait]
impl <S: State> Middleware<S> for Logger {
    async fn handle(self:Arc<Self>, ctx: Context<S>, next: Next) -> Result {
        let start = Instant::now();
        let result = next().await;
        println!("time elapsed: {}ms", start.elapsed().as_millis());
        result
    }
}

is_middleware(Logger);
```

#### Error Handling

You can catch or straightly throw out an error returned by next.

```rust
use roa::core::{App, throw, StatusCode};
use async_std::task::spawn;
use log::info;

#[async_std::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    App::new(())
        .gate_fn(|ctx, next| async move {
            // catch
            if let Err(err) = next().await {
                // teapot is ok
                if err.status_code != StatusCode::IM_A_TEAPOT {
                    return Err(err)
                }
            }
            Ok(())
        })
        .gate_fn(|ctx, next| async move {
            next().await?; // just throw
            unreachable!()
        })
        .end(|_ctx| async move {
            throw!(StatusCode::IM_A_TEAPOT, "I'm a teapot!")
        })
        .listen("127.0.0.1:8000", |addr| {
            info!("Server is listening on {}", addr)
        })?
        .await?;
    Ok(())
}
```

- **error_handler**

App has an error_handler to handle error thrown by the top middleware.
This is the error_handler:

```rust
use roa::core::{Context, Error, Result, Model, ErrorKind};
pub async fn error_handler<M: Model>(mut context: Context<M>, err: Error) -> Result {
    // set status code to err.status_code.
    context.resp_mut().await.status = err.status_code;
    if err.expose {
        // write err.message to response body if err.expose.
        context.resp_mut().await.write_str(&err.message);
    }
    if err.kind == ErrorKind::ServerError {
        // thrown to hyper
        Err(err)
    } else {
        // caught
        Ok(())
    }
}
```

Errors thrown by this error_handler will be handled by hyper.

### Application

`roa::core::App` is the entry point of Roa program. It has two functions, the one is to register middleware, the another is to serve as a HTTP Server.

#### Register Middlewares

- **gate**

`App::gate` is a common method to register all kinds of middlewares, whatever functional middlewares or trait middlewares.

- **gate_fn**

A sugar to match a lambda as a middleware.

`App::gate` cannot match a lambda without parameter type indication.

```rust
use roa_core::{App, Context, Next};

let mut app = App::new(());
// app.gate(|ctx, next| async move { next().await }); compile fails.
app.gate(|ctx: Context<()>, next: Next| async move { next().await });
```

However, with `App::gate_fn`, you can match a lambda without type indication.

```rust
use roa_core::{App, Next};

let mut app = App::new(());
app.gate_fn(|ctx, next| async move { next().await });
```

- **end**

A sugar to match a function pointer like `async fn(Context<S>) -> impl Future`
and use it as a middleware(endpoint).

As the ducument of `Middleware`, an endpoint is defined as a template:

```rust
use roa_core::{App, Context, Result};
use std::future::Future;

fn endpoint<F>(ctx: Context<()>) -> F
where F: 'static + Send + Future<Output=Result> {
    unimplemented!()
}
```

However, an async function is not a template,
it needs a transfer function to suit for `App::gate`.

```rust
use roa_core::{App, Context, Result, State, Middleware};
use std::future::Future;

async fn endpoint(ctx: Context<()>) -> Result {
    Ok(())
}

fn transfer<S, F>(endpoint: fn(Context<S>) -> F) -> impl Middleware<S>
where S: State,
      F: 'static + Send + Future<Output=Result> {
    endpoint
}

App::new(()).gate(transfer(endpoint));
```

And `App::end` is a wrapper of `App::gate` with this transfer function.

```rust
use roa_core::App;
App::new(()).end(|_ctx| async { Ok(()) });
```

#### Run

- **listen**

Try to listen on a socket addr, return a server, and pass real addr to the callback.

Try to listen on port `0` will get a random unused port.

```rust
use roa::core::App;

let server = App::new(())
    .listen("127.0.0.1:8000", |addr| {
        println!("Server is listening on {}", addr)
    })?;
server.await?;    
```

- **run**

Try to listen on an unused port of 0.0.0.0, return a server and the real addr it binds.

```rust
use roa::core::App;

let (addr, server) = App::new(())
    .run()?;
println!("Server is listening on {}", addr)    
server.await?;    
```

- **run_local**

Try to listen on an unused port of 127.0.0.1, return a server and the real addr it binds.

```rust
use roa::core::App;

let (addr, server) = App::new(())
    .run_local()?;
println!("Server is listening on {}", addr)    
server.await?;    
```


#### Graceful Shutdown

Roa app runs on `hyper::Server`, which supports graceful shutdown.

```rust,no_run
use roa::core::App;
use futures::channel::oneshot;

#[async_std::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Prepare some signal for when the server should start shutting down...
    let (tx, rx) = oneshot::channel::<()>();
    let server = App::new(())
        .listen("127.0.0.1:8000", |addr| {
            println!("Server is listening on {}", addr)
        })?
        .with_graceful_shutdown(async {
            rx.await.ok();
        });
    // Await the `server` receiving the signal...
    server.await;
    
    // And later, trigger the signal by calling `tx.send(())`.
    let _ = tx.send(());
    Ok(())
}
```

### Context

A structure to pass response, request and other data between middlewares.

Type of the first parameter in a middleware.

- **Example**

```rust
use roa::core::App;
use log::info;
use async_std::fs::File;

#[async_std::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = App::new(())
        .gate_fn(|ctx, next| async move {
            info!("{} {}", ctx.method().await, ctx.uri().await);
            next().await
        })
        .end(|mut ctx| async move {
            ctx.resp_mut().await.write(File::open("assets/welcome.html").await?);
            Ok(())
        })
        .listen("127.0.0.1:8000", |addr| {
            info!("Server is listening on {}", addr)
        })?;
    server.await;
    Ok(())
}
```

There are too many build-in methods and extensions in `Context`, however, only the data passing will be talked about in this section.

#### Storage

There is a scoped storage in `Context`.

```rust
use roa::core::App;
use async_std::task::spawn;
use http::{StatusCode, Method};

struct Symbol;
struct AnotherSymbol;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (addr, server) = App::new(())
        .gate_fn(|mut ctx, next| async move {
            ctx.store::<Symbol>("id", "1".to_owned()).await;
            next().await
        })
        .end(|ctx| async move {
            assert_eq!(1, ctx.load::<Symbol>("id").await.unwrap().parse::<i32>()?);
            assert!(ctx.load::<AnotherSymbol>("id").await.is_none());
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let resp = reqwest::get(&format!("http://{}/path", addr)).await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

Each type has a namespace to store and load key-value pair in storage, you can define a type as a unique symbol, others cannot access this namespace without this symbol.

This storage can only be used to store string key-value pair, like query pairs, router parameters, and parsed headers. 

#### State 

If you want to pass rust objects between middleware, you can use state.

```rust
use roa::core::{App, Model};
use log::info;
use async_std::task::spawn;
use http::StatusCode;

// define custom model
struct AppModel {
    default_id: u64,
}

// define custom state
struct AppState {
    id: u64,
}

impl AppModel {
    fn new() -> Self {
        Self {
            default_id: 0,
        }
    }
}

// implement Model for custom model
impl Model for AppModel {
    type State = AppState;
    fn new_state(&self) -> Self::State {
        AppState {
            id: self.default_id,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // construct a new model and pass it to App.
    let (addr, server) = App::new(AppModel::new())
        .gate_fn(|mut ctx, next| async move {
            ctx.state_mut().await.id = 1;
            next().await
        })
        .end(|ctx| async move {
            let id = ctx.state().await.id;
            assert_eq!(1, id);
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let resp = reqwest::get(&format!("http://{}", addr)).await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

Each time a new context would be constructed, the `app.model.new_state` will be invoked to generate new state and pass it by context.

You can use `Context::state()` to get a immutable reference or `Context::state_mut()` to get a mutable reference.

`Model` and `State` are both `()` by default, you can define custom model and state type by implement trait `Model` for your model.

- **constraint**

You can constrain type of `State` in a common middlewares. 

```rust
use roa::core::{Context, State, Result, async_trait};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[async_trait]
trait Cache {
    async fn store<B: Serialize>(&self, object: &B) -> Result;
    
    async fn load<B: DeserializeOwned>(&self, id: usize) -> Result<Option<B>>;
}

async fn cache_task<S>(ctx: Context<S>, next: Next) -> Result 
where S: State + Cache
{
    // do some job
    unimplemented!()
}
```

### Body

The `roa::core` provides several methods to read/write body.

```rust
use roa::core::{Context, Result};
use futures::AsyncReadExt;
use futures::io::BufReader;
use async_std::fs::File;

async fn get(mut ctx: Context<()>) -> Result {
    // roa::core::Body implements futures::AsyncBufRead.
    let mut data = String::new();
    ctx.req_mut().await.read_to_string(&mut data).await?;
    println!("data: {}", data);

    ctx.resp_mut()
       .await
       // write object implementing futures::AsyncRead
       .write(File::open("assets/author.txt").await?)
       // write object implementing futures::AsyncBufRead
       .write_buf(BufReader::new(File::open("assets/author.txt").await?))
       .write_buf(b"Hello, World!".as_ref())
       // write `impl ToString`
       .write_str("I am Roa.")
       // write `impl Into<Vec<u8>>`
       .write_bytes(b"Hey Roa.".as_ref());
    Ok(())
}
```

These methods are useful, but they do not deal with headers, especially `Content-*` headers.

The `PowerBody` provides more powerful methods to handle it. Add `use roa::body::PowerBody` or `use roa::preload::*` to use this extension.

```rust
use roa::core::{Context, Result};
use roa::body::PowerBody;
use serde::{Serialize, Deserialize};
use askama::Template;
use async_std::fs::File;
use futures::io::BufReader;

#[derive(Debug, Serialize, Deserialize, Template)]
#[template(path = "user.html")]
struct User {
    id: u64,
    name: String,
}

async fn get(mut ctx: Context<()>) -> Result {
    // deserialize User from request automatically by Content-Type.
    let mut user: User = ctx.read().await?;

    // deserialize as json.
    user = ctx.read_json().await?;

    // deserialize as x-form-urlencoded.
    user = ctx.read_form().await?;

    // serialize object and write it to body,
    // set "Content-Type"
    ctx.write_json(&user).await?;

    // open file and write it to body,
    // set "Content-Type" and "Content-Disposition"
    ctx.write_file("assets/welcome.html").await?;

    // write text,
    // set "Content-Type"
    ctx.write_text("Hello, World!").await?;

    // write object implementing AsyncBufRead,
    // set "Content-Type"
    ctx.write_octet(BufReader::new(File::open("assets/author.txt").await?)).await?;

    // render html template, based on [askama](https://github.com/djc/askama).
    // set "Content-Type"
    ctx.render(&user).await?;
    Ok(())
}
```
### Header

You can straightly use raw `http::header::HeaderMap` in roa,
but you have to transfer value type between HeaderValue and string then
deal with other errors (not `roa::core::Error`) by yourself.

```rust
use roa::core::{Context, Result, Error, StatusCode};
use roa::core::header::{ORIGIN, CONTENT_TYPE};

async fn get(mut ctx: Context<()>) -> Result {
    if let Some(value) = ctx.req().await.headers.get(ORIGIN) {
        // handle `ToStrError`
        let origin = value.to_str().map_err(|_err| Error::new(StatusCode::BAD_REQUEST, "", true))?;
        println!("origin: {}", origin);
    }
    // handle `InvalidHeaderValue`
    ctx.resp_mut()
       .await
       .headers
       .insert(
           CONTENT_TYPE,
           "text/plain".parse().map_err(|_err| Error::new(StatusCode::BAD_REQUEST, "", true))?
       );
    Ok(())
}
```

Dealing with errors is necessary but sometimes can be annoying.

If you are finding some simpler methods to deal with header value, `FriendlyHeaders` is suit for you. Add `use roa::header::FriendlyHeaders` or `use roa::preload::*` to use this extension.

```rust
use roa::core::{Context, Result, StatusCode};
use roa::core::header::{ORIGIN, CONTENT_TYPE};
use roa::header::FriendlyHeaders;

async fn get(mut ctx: Context<()>) -> Result {
    println!("origin: {}", ctx.req().await.must_get(ORIGIN)?);
    ctx.resp_mut()
       .await
       .insert(CONTENT_TYPE, "text/plain")?;
    Ok(())
}
```

### Query

`roa::query` provides a middleware `query_parser` and a context extension `Query`.

- **Example**

```rust
use roa::query::{query_parser, Query};
use roa::core::{App, StatusCode};
use async_std::task::spawn;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (addr, server) = App::new(())
        .gate(query_parser)
        .end(|ctx| async move {
            assert_eq!("Hexilee", ctx.must_query("name").await?.as_ref());
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let resp = reqwest::get(&format!("http://{}?name=Hexilee", addr)).await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

You can add `use roa::query::Query` or `use roa::preload::*` to use this extension.

But attention please, this extension must be used in downstream of middleware `query_parser`, otherwise you cannot get expected query variable. 

### Router

`roa::router` provides a configurable and nestable router.

#### Configure router

```rust
use roa::core::{Context, Result, App};
use roa::router::Router;

let mut router = Router::new();

async fn get(ctx: Context<()>) -> Result {
    unimplemented!()
}

// use a middleware
router.gate_fn(|ctx, next| async move { next().await });

// register a function
router.get("/welcome.html", get);

// register a lambda
router.post("/create-resource", |ctx| async move { Ok(()) });

// register on all methods
router.all("/all", |ctx| async move { Ok(()) });

let mut app = App::new(());

app.gate(router.routes("/prefix")?);
```

#### Dynamic path

Routers can route on dynamic path.

```rust
use roa::core::{Context, Result, App};
use roa::router::Router;

let mut router = Router::new();

async fn segment_variable(ctx: Context<()>) -> Result {
    unimplemented!()
}

async fn wildcard(ctx: Context<()>) -> Result {
    unimplemented!()
}

// segment variable
// one variable can only match one path segment.
// "/welcome.html" is matched.
// "/dir/welcome.html" is not matched.
router.get("/:file", segment_variable);

// wildcard variable
// "/welcome.html" is matched.
// "/dir/welcome.html" is also matched.
router.post("/*{file}", |ctx| async move { Ok(()) });

let mut app = App::new(());

app.gate(router.routes("/static")?);
```

- **Get router parameter**

To get variables in router, add `use roa::router::RouterParam` or `use roa::preload::*` to use this extension.

```rust
use roa::core::{Context, Result, App};
use roa::router::Router;
use roa::preload::*;
use serde_json::json;

let mut router = Router::new();

async fn get(mut ctx: Context<()>) -> Result {
    let id: u64 = ctx.must_param("id").await?.parse()?;
    ctx.write_json(&json!({"id": id})).await
}

router.get("/:id", get);

let mut app = App::new(());

app.gate(router.routes("/user")?);
```

Now, getting path `/user/0` will receive `{"id": 0}`

#### Nested router

Routers can be nested.

```rust
use roa::core::{Context, Result, App};
use roa::router::Router;
use roa::preload::*;
use serde_json::json;

let mut router = Router::new();

let mut user_router = Router::new();

async fn get(ctx: Context<()>) -> Result {
    let id: u64 = ctx.must_param("id").await?.parse()?;
    ctx.write_json(&json!({"id": id})).await
}

user_router.get("/:id", get);

// include
router.include("/user", user_router);

let mut app = App::new(());

app.gate(router.routes("/")?);
```

Getting `/user/0` will receive `{"id": 0}`

### Authentication

Roa provides two solutions for authentication.

#### Cookie

`roa::cookie` provides a middleware `cookie_parser` and a context extension `Cookier`.

> `roa::cookie` need `cookies` feature, add it to Cargo.toml:
> 
> ```toml
> roa = { version = "0.4", features = ["cookies"] }
> ```
> 

- **Example**

```rust
use roa::cookie::{cookie_parser, Cookier};
use roa::core::{App, StatusCode};
use roa::core::header::COOKIE;
use async_std::task::spawn;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (addr, server) = App::new(())
        .gate(cookie_parser)
        .end(|mut ctx| async move {
            assert_eq!("Hexilee", ctx.must_cookie("name").await?);
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let client = reqwest::Client::new();
    let resp = client
        .get(&format!("http://{}", addr))
        .header(COOKIE, "name=Hexilee")
        .send()
        .await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

You can add `use roa::cookie::Cookier` or `use roa::preload::*` to use this extension.

But attention please, this method `Cookier::cookie` or `Cookier::mut_cookie` must be used in downstream of middleware `cookie_parser`, otherwise you cannot get expected cookie. 

- **set_cookie**

The `Cookier` extension also provide a method to set cookie.

`Cookier::set_cookie` sets a cookie in pecent-encoding.

```rust
use roa::cookie::{Cookier, Cookie};
use roa::core::{App, StatusCode};
use async_std::task::spawn;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (addr, server) = App::new(())
        .end(|mut ctx| async move {
            ctx.set_cookie(Cookie::new("name", "Hexi Lee")).await?;
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let resp = reqwest::get(&format!("http://{}", addr)).await?;
    assert_eq!(StatusCode::OK, resp.status());
    let cookie = resp.cookies().find(|cookie| cookie.name() == "name");
    assert!(cookie.is_some());
    assert_eq!("Hexi%20Lee", cookie.unwrap().value());
    Ok(())
}
```

#### JWT

`roa::jwt` module provides middlewares `guard` and `guard_by` and a context extension `JwtVerifier`.

> `roa::jwt` need `jwt` feature, add it to Cargo.toml:
> 
> ```toml
> roa = { version = "0.4", features = ["jwt"] }
> ```
> 

```rust
use roa::core::App;
use roa::jwt::guard;

const SECRET: &str = "123456";

let mut app = App::new(());
app.gate(guard(SECRET));
```

The `guard` function receive a secret and return a middleware to guard its downstream.

The json web token should be deliver by request header "authorization", in format of `Authorization: Bearer <token>`.

- **Get claims**

You can add `use roa::jwt::JwtVerifier` or `use roa::preload::*` to use the jwt extension.

But attention please, this extension must be used in downstream of `guard` or `guard_by`, otherwise you cannot get expected claims. 

```rust
use roa::core::{Context, Result};
use roa::preload::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct User {
    sub: String,
    company: String,
    exp: u64,
    id: u64,
    name: String,
}

async fn get(ctx: Context<()>) -> Result {
    let user: User = ctx.claims().await?;
    // do something
    Ok(())
}

```

- **Full example**

```rust
use roa::jwt::{guard, JwtVerifier};
use roa::core::{App, StatusCode};
use roa::core::header::AUTHORIZATION;
use async_std::task::spawn;
use jsonwebtoken::{encode, Header};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize, Deserialize)]
struct User {
    sub: String,
    company: String,
    exp: u64,
    id: u64,
    name: String,
}

const SECRET: &str = "123456";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new(());
    let (addr, server) = app
        .gate(guard(SECRET))
        .end(move |ctx| async move {
            let user: User = ctx.claims().await?;
            assert_eq!(0, user.id);
            assert_eq!("Hexilee", &user.name);
            Ok(())
        })
        .run_local()?;
    spawn(server);
    let user = User {
        sub: "user".to_string(),
        company: "None".to_string(),
        exp: (SystemTime::now() + Duration::from_secs(86400))
            .duration_since(UNIX_EPOCH)?
            .as_secs(), // one second ago
        id: 0,
        name: "Hexilee".to_string(),
    };

    let client = reqwest::Client::new();
    let resp = client
        .get(&format!("http://{}", addr))
        .header(
            AUTHORIZATION,
            format!(
                "Bearer {}",
                encode(&Header::default(), &user, SECRET.as_bytes())?
            ),
        )
        .send()
        .await?;
    assert_eq!(StatusCode::OK, resp.status());
    Ok(())
}
```

- **Configured verification**

The `guard` use a default verification config, if you want to use a custom config, use `guard_by` and `Validation`:

```rust
use roa::core::App;
use roa::jwt::{guard_by, Validation};

const SECRET: &str = "123456";

let mut app = App::new(());
let mut validation = Validation::default();
validation.set_audience("admin");
app.gate(guard_by(SECRET, validation));
```

The `JwtVerifier` also provides a method to verify token by custom validation:

```rust
use roa::core::{Context, Result};
use roa::preload::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct User {
    sub: String,
    company: String,
    exp: u64,
    id: u64,
    name: String,
    aud: Vec<String>,
}

// this endpoint can only be accessed by admin
async fn delete_user(ctx: Context<()>) -> Result {
    let mut validation = Validation::default();
    validation.set_audience("admin");
    let user: User = ctx.verify(&validation).await?;
    // do something
    Ok(())
}

```

### Database
#### diesel
#### sled

### API
#### Restful
#### GraphQL

### Other Useful Extensions
#### Compress

`roa::compress` provides a transparent content compression middleware.

> `roa::compress` need `compress` feature, add it to Cargo.toml:
> 
> ```toml
> roa = { version = "0.4", features = ["compress"] }
> ```

```rust
use roa::core::App;
use roa::compress::{Compress, Level};

let mut app = App::new(());
app.gate(Compress(Level::Fastest));
```
Just use it, and it will negotiate with client and compress response body automatically, supports gzip, deflate, brotli, zstd and identity.

#### Logger

The `roa::logger` provides a middleware `logger`.

```rust
use roa::core::App;
use roa::logger::logger;

let mut app = App::new(());

// just use it
app.gate(logger);
```

`logger` middleware to log information about request and response.

Based on crate `log`, the log level must be greater than `INFO` to log all information,
and should be greater than `ERROR` when you need error information only.

#### CORS

A middleware to deal with Cross-Origin Resource Sharing (CORS).

- **Default**

The default Cors middleware works well, it will use "origin" in request as value of response header "access-control-allow-origin", and set "access-control-allow-credentials" to "true".

And in preflight request,
it will set "GET,HEAD,PUT,POST,DELETE,PATCH" as value of "access-control-allow-methods",
and set "access-control-max-age" to "86400".

Build a default Cors middleware:

```rust
use roa::core::App;
use roa::cors::Cors;

let default_cors = Cors::builder().build();
let mut app = App::new(());
app.gate(default_cors);
```

- **Config**

You can also configure it:

```rust
use roa::cors::Cors;
use roa::core::App;
use roa::core::header::{CONTENT_DISPOSITION, AUTHORIZATION};
use http::Method;

let configured_cors = Cors::builder()
    .allow_origin(Some("github.com".to_owned()))
    .allow_methods(vec![Method::GET, Method::POST])
    .expose_headers(vec![CONTENT_DISPOSITION])
    .allow_headers(vec![AUTHORIZATION])
    .max_age(60)
    .credentials(false)
    .build();
let mut app = App::new(());
app.gate(configured_cors);

```

#### Forward

`roa::forward` provides a context extension `Forward`, which is designed to parse `X-Forwarded-*` request headers.

- **host**
    - If `"x-forwarded-host"` is set and valid, use it.
    - Else if `"host"` is set and valid, use it.
    - Else throw `Err(400 BAD REQUEST)`.

```rust
use roa::core::{Context, Result};
use roa::forward::Forward;

async fn get(ctx: Context<()>) -> Result {
    println!("host: {}", ctx.host().await?);
    Ok(())
}
```

- **client_ip**
    - If `"x-forwarded-for"` is set and valid, use the first ip.
    - Else use the ip of `Context::remote_addr()`.

```rust
use roa::core::{Context, Result};
use roa::forward::Forward;

async fn get(ctx: Context<()>) -> Result {
    println!("client ip: {}", ctx.client_ip().await);
    Ok(())
}
```

- **forwarded_ips**
    - If `"x-forwarded-for"` is set and valid, use it.
    - Else return an empty vector.

```rust
use roa::core::{Context, Result};
use roa::forward::Forward;

async fn get(ctx: Context<()>) -> Result {
    println!("forwarded ips: {:?}", ctx.forwarded_ips().await);
    Ok(())
}
```

- **forwarded_proto**

    - If `"x-forwarded-proto"` is not set, return None.
    - If `"x-forwarded-proto"` is set but fails to string, return `Some(Err(400 BAD REQUEST))`.

```rust
use roa::core::{Context, Result};
use roa::forward::Forward;

async fn get(ctx: Context<()>) -> Result {
    if let Some(result) = ctx.forwarded_proto().await {
        println!("forwarded proto: {}", result?);
    }
    Ok(())
}
```

### Protocol

WIP...

#### Websocket
#### HTTPS 

## Advanced


### Context 

#### Deadlock

Storage, state, request and response are all guarded by a `RwLock`. In `Roa v0.4`, deadlock can be avoided in many cases, because only the `&mut Context` can get `RwLockWriteGuard`

#### Deref Body

### Router
#### Match Priority
#### Stateful Endpoint

### Body

#### Writing Performance

### Runtime


