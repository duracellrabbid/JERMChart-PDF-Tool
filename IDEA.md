# Brainstorming for Jermchart PDF Tool

## Overview
This project is meant to be a supplementary tool to pre-process any PDF files that will be use for RAG ingestion. 

## Why?
Some PDF files are encrypted. Unless specifically built in the RAG ingestion pipeline, the pipeline cannot process the PDFs for ingestion, resulting in errors. Most users are not technically inclined to detect such issue. Even if they know, they will find it difficult to remove the encryptions for processing. This tool aims to inspect the PDF and allow the user to save an unencrypted copy of the PDF for processing. Of course, this is provided that the user knows the password to the PDF. 

## What this tool will not do
- Brute-force decrypt the PDF file

## Tech stack
Floating between Python and Rust. Python is considered due to the rich variety of libraries and a mature eco-system. Rust is the in-thing now and there is no harm using this project as a starting point for Rust. 
